'use strict';

/* ---------- helpers ---------- */
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const ic = id => `<svg class="ic"><use href="#${id}"/></svg>`;
const DAY = 86400000;
const pad = n => String(n).padStart(2, '0');
const MONTHS = ['января', 'февраля', 'марта', 'апреля', 'мая', 'июня', 'июля', 'августа', 'сентября', 'октября', 'ноября', 'декабря'];
const MONTHS_N = ['Январь', 'Февраль', 'Март', 'Апрель', 'Май', 'Июнь', 'Июль', 'Август', 'Сентябрь', 'Октябрь', 'Ноябрь', 'Декабрь'];
const MONTHS_S = ['янв', 'фев', 'мар', 'апр', 'мая', 'июн', 'июл', 'авг', 'сен', 'окт', 'ноя', 'дек'];
const WD = ['Вс', 'Пн', 'Вт', 'Ср', 'Чт', 'Пт', 'Сб'];
const WD_FULL = ['Воскресенье', 'Понедельник', 'Вторник', 'Среда', 'Четверг', 'Пятница', 'Суббота'];
const WD_MON = ['Пн', 'Вт', 'Ср', 'Чт', 'Пт', 'Сб', 'Вс'];

function plural(n, a, b, c) {
  const m10 = n % 10, m100 = n % 100;
  if (m10 === 1 && m100 !== 11) return a;
  if (m10 >= 2 && m10 <= 4 && (m100 < 12 || m100 > 14)) return b;
  return c;
}
const fmtT = ms => { const d = new Date(ms); return `${pad(d.getHours())}:${pad(d.getMinutes())}`; };
const fmtTS = ms => { const d = new Date(ms); return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`; };
const fmtDate = ms => { const d = new Date(ms); return `${pad(d.getDate())}.${pad(d.getMonth() + 1)}.${d.getFullYear()}`; };
function fmtDur(ms, secs = true) {
  let s = Math.max(0, Math.round(ms / 1000));
  const h = Math.floor(s / 3600); s %= 3600;
  const m = Math.floor(s / 60); s %= 60;
  if (h) return `${h} ч ${m} мин`;
  if (m) return secs ? `${m} мин ${pad(s)} с` : `${m} мин`;
  return `${s} с`;
}
const fmtSec = s => `${Math.floor(s / 60)}:${(s % 60).toFixed(1).padStart(4, '0')}`;
const dayStart = ms => { const d = new Date(ms); d.setHours(0, 0, 0, 0); return d.getTime(); };
const dayKey = ms => { const d = new Date(ms); return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`; };
const keyStart = k => { const [y, m, d] = k.split('-').map(Number); return new Date(y, m - 1, d).getTime(); };
const addDays = (ms, n) => { const d = new Date(ms); d.setDate(d.getDate() + n); return d.getTime(); };
const nextDay = ms => addDays(ms, 1);
const nextMonth = ms => { const d = new Date(ms); return new Date(d.getFullYear(), d.getMonth() + 1, 1).getTime(); };
const wdMon = d => (d.getDay() + 6) % 7;
function dayLabel(k, short) {
  const t = dayStart(Date.now()), s = keyStart(k);
  if (s === t) return 'Сегодня';
  if (s === addDays(t, -1)) return 'Вчера';
  const d = new Date(s);
  return short ? `${WD[d.getDay()]}, ${d.getDate()}.${pad(d.getMonth() + 1)}` : `${d.getDate()} ${MONTHS[d.getMonth()]}`;
}
function dayTitle(k) {
  const d = new Date(keyStart(k));
  const base = `${d.getDate()} ${MONTHS[d.getMonth()]}${d.getFullYear() !== new Date().getFullYear() ? ' ' + d.getFullYear() : ''}`;
  const rel = dayLabel(k);
  return rel === 'Сегодня' || rel === 'Вчера' ? `${rel}, ${base}` : `${WD_FULL[d.getDay()]}, ${base}`;
}
function fmtAgo(ms) {
  if (!ms) return 'давно';
  const diff = Date.now() - ms;
  if (diff < 60e3) return 'только что';
  const m = Math.floor(diff / 60e3);
  if (m < 60) return `${m} ${plural(m, 'минуту', 'минуты', 'минут')} назад`;
  const today = dayStart(Date.now());
  if (ms >= today) return `сегодня в ${fmtT(ms)}`;
  if (ms >= addDays(today, -1)) return `вчера в ${fmtT(ms)}`;
  const d = new Date(ms);
  const y = d.getFullYear() !== new Date().getFullYear() ? ` ${d.getFullYear()}` : '';
  return `${d.getDate()} ${MONTHS[d.getMonth()]}${y} в ${fmtT(ms)}`;
}
const hue = id => (Number(BigInt.asUintN(32, BigInt(id)) % 360n) * 7) % 360;
function initials(name) {
  const p = String(name || '?').replace(/^@/, '').trim().split(/\s+/).filter(Boolean);
  return ((p[0]?.[0] || '?') + (p[1]?.[0] || '')).toUpperCase();
}
const isNarrow = () => matchMedia('(max-width: 720px)').matches;
const isTouch = () => matchMedia('(hover: none)').matches;
const HIDDEN_TG = { recently: 'был(а) недавно', week: 'был(а) на этой неделе', month: 'был(а) в этом месяце', long: 'был(а) давно', empty: 'скрыто' };
const THEMES = [
  ['night', 'Ночь', '#0b0e14', '#3ddc84'],
  ['amoled', 'AMOLED', '#000000', '#34e07a'],
  ['light', 'Светлая', '#eef1f6', '#12b76a'],
  ['violet', 'Фиолет', '#0f0b1a', '#b18cff'],
  ['matrix', 'Матрица', '#020804', '#00ff88'],
  ['crimson', 'Багровая', '#120a0c', '#ff4d6d']
];
const SOUNDS = [['none', 'Без звука'], ['drop', 'Капля'], ['bell', 'Колокольчик'], ['chime', 'Перезвон'], ['pulse', 'Пульс'], ['glass', 'Стекло'], ['custom', 'Свой звук']];
const FG_OPTS = [[500, '0,5 с'], [1000, '1 с'], [2000, '2 с'], [5000, '5 с']];
const BG_OPTS = [[10000, '10 с'], [30000, '30 с'], [60000, '1 мин'], [300000, '5 мин']];
const RANGES = [['7', '7 дней'], ['30', '30 дней'], ['90', '3 месяца'], ['all', 'Всё время'], ['custom', 'Свой']];

/* ---------- state ---------- */
let invoke, listen;
const S = {
  stage: 'loading', platform: 'desktop', me: null, guest: false, hasApi: false, settings: {}, version: '', customSound: false,
  phone: '', hint: '',
  targets: new Map(), order: [], selected: null, archive: new Map(),
  view: 'person', tab: 'day', logs: new Map(), day: null, keys: null, net: true,
  range: { preset: '7', from: null, to: null }, metric: 'entries', histDays: 20, full: false,
  msgr: localStorage.getItem('oe-msgr') || 'telegram', selBy: {}, discState: null
};

document.documentElement.dataset.theme =
  localStorage.getItem('oe-theme-' + (localStorage.getItem('oe-msgr') || 'telegram')) ||
  localStorage.getItem('theme') || 'night';

/* ---------- messengers ---------- */
// id, name, brand icon symbol, state, brand colour.
// Only Telegram can actually read presence. Viber/TikTok give no status to
// outside apps at all, so they are not listed. Discord is planned (own bot).
const MSGRS = [
  ['telegram', 'Telegram', 'm-telegram', 'active', '#29a9ea'],
  ['discord', 'Discord', 'm-discord', 'active', '#5865f2'],
  ['whatsapp', 'WhatsApp', 'm-whatsapp', 'closed', '#25d366']
];
const msgrOf = id => MSGRS.find(m => m[0] === id) || MSGRS[0];
// Messengers with real tracking (own list + journal) vs. info-only panels.
const LIVE_MSGRS = ['telegram', 'discord'];
const isInfoMsgr = id => !LIVE_MSGRS.includes(id);
function msgrTheme(id) {
  return localStorage.getItem('oe-theme-' + id) || localStorage.getItem('theme') || 'night';
}

function setTheme(t) {
  if (!THEMES.some(x => x[0] === t)) t = 'night';
  document.documentElement.dataset.theme = t;
  localStorage.setItem('theme', t);
  if (typeof S !== 'undefined' && S.msgr) localStorage.setItem('oe-theme-' + S.msgr, t);
  if (invoke && S.platform === 'android') {
    const bg = THEMES.find(x => x[0] === t)[2];
    invoke('set_bars', { color: bg, light: t === 'light' }).catch(() => {});
  }
}

/** Draws the messenger switcher: a button with the current messenger that opens a list. */
function renderSwitch() {
  const host = $('#msgr-switch');
  if (!host) return;
  const [, name, icon, , color] = msgrOf(S.msgr);
  host.innerHTML = `<button class="msgr-btn" id="msgr-btn" aria-haspopup="true">
      <span class="m-ico" style="color:${color}">${ic(icon)}</span>
      <span class="m-name">${esc(name)}</span>
      <svg class="ic chev"><use href="#i-chev"/></svg></button>
    <div class="msgr-menu" id="msgr-menu" hidden></div>`;
  $('#msgr-btn', host).onclick = toggleSwitch;
}
function msgrMenuHtml() {
  return MSGRS.map(([id, name, icon, state, color]) => {
    const hint = { active: '', soon: 'скоро', closed: 'закрыт' }[state] || '';
    return `<div class="msgr-row ${S.msgr === id ? 'sel' : ''}" data-id="${id}">
      <span class="m-ico" style="color:${color}">${ic(icon)}</span>
      <span class="m-name">${esc(name)}</span>
      ${hint ? `<span class="m-hint">${hint}</span>` : ''}
      ${S.msgr === id ? `<svg class="ic chk"><use href="#i-check"/></svg>` : ''}
      <button class="icon-btn m-theme" data-theme-for="${id}" title="Тема для ${esc(name)}">${ic('i-palette')}</button>
    </div>`;
  }).join('');
}
function toggleSwitch() {
  const menu = $('#msgr-menu');
  if (!menu) return;
  if (!menu.hidden) return closeSwitch();
  menu.innerHTML = msgrMenuHtml();
  menu.hidden = false;
  $('#msgr-btn')?.classList.add('open');
  menu.onclick = e => {
    const pal = e.target.closest('[data-theme-for]');
    if (pal) { e.stopPropagation(); openMsgrTheme(pal.dataset.themeFor); return; }
    const row = e.target.closest('.msgr-row');
    if (row) { closeSwitch(); switchMsgr(row.dataset.id); }
  };
  setTimeout(() => document.addEventListener('mousedown', outsideSwitch), 0);
}
function outsideSwitch(e) {
  if (!e.target.closest('#msgr-switch')) closeSwitch();
}
function closeSwitch() {
  const menu = $('#msgr-menu');
  if (menu) menu.hidden = true;
  $('#msgr-btn')?.classList.remove('open');
  document.removeEventListener('mousedown', outsideSwitch);
}

function switchMsgr(id) {
  if (!msgrOf(id) || id === S.msgr) { applyMsgrTheme(id); return; }
  const prev = S.msgr;
  S.msgr = id;
  localStorage.setItem('oe-msgr', id);
  applyMsgrTheme(id);
  renderSwitch();
  document.body.classList.toggle('other-msgr', isInfoMsgr(id));
  // Each messenger remembers its own selected person.
  S.selBy[prev] = S.selected;
  S.selected = S.selBy[id] ?? null;
  S.view = 'person';
  S.logs.clear();
  $('#btn-archive').style.display = id === 'telegram' && !S.guest ? '' : 'none';
  if (id === 'telegram') loadTelegram();
  else if (id === 'discord') showDiscord();
  else renderOtherMsgr(id);
}
function applyMsgrTheme(id) {
  const t = msgrTheme(id);
  setTheme(t);
  MSGRS.forEach(m => document.body.classList.toggle('msgr-' + m[0], m[0] === id));
  $$('.theme-opt').forEach(x => x.classList.toggle('sel', x.dataset.t === t));
}

/** Small theme picker for one messenger (from the switcher's palette button). */
function openMsgrTheme(id) {
  const name = msgrOf(id)[1];
  const cur = msgrTheme(id);
  const m = modal(`<div class="m-head"><h3>Тема · ${esc(name)}</h3><button class="icon-btn" data-close>${ic('i-x')}</button></div>
    <div class="m-body"><p class="note-small" style="margin:0 0 12px">Своя тема для этого мессенджера — применяется, когда он выбран.</p>
    <div class="themes">${THEMES.map(([k, n, bg, ac]) => `<button class="theme-opt ${cur === k ? 'sel' : ''}" data-t="${k}">
      <div class="sw" style="background:${bg};border:1px solid rgba(128,128,128,.25)"><i style="background:${ac};box-shadow:0 0 10px ${ac}"></i></div>${n}</button>`).join('')}</div></div>`);
  $$('.theme-opt', m.el).forEach(b => (b.onclick = () => {
    $$('.theme-opt', m.el).forEach(x => x.classList.toggle('sel', x === b));
    localStorage.setItem('oe-theme-' + id, b.dataset.t);
    if (id === S.msgr) setTheme(b.dataset.t);
  }));
}

/** Info-only screen for a messenger that cannot be tracked (WhatsApp). */
function renderOtherMsgr(id) {
  closeSwitch();
  const [, name, icon, , color] = msgrOf(id);
  $('#count').textContent = '';
  $('#net').style.display = 'none';
  $('#guest-banner').hidden = true;
  $('#list').innerHTML = `<button class="empty-list msgr-empty" id="msgr-empty"><svg style="color:${color}"><use href="#${icon}"/></svg><div>${esc(name)}<br>Наблюдение закрыто.<br><span class="link">почему</span></div></button>`;
  $('#msgr-empty').onclick = () => { if (isNarrow()) slideIn(); };
  $('#detail').innerHTML = `<div class="welcome"><button class="icon-btn back-btn msgr-back" id="msgr-back">${ic('i-back')}</button><div>
    <svg class="big" style="color:${color}"><use href="#${icon}"/></svg>
    <h2>${esc(name)}<span class="badge">закрыто</span></h2>
    <div class="msgr-panel">
      <p class="confirm-text">Невозможно подвязать ваши контакты по номеру телефона: за это WhatsApp может заблокировать ваш номер. Поэтому такую функцию мы закрыли.</p>
      <div class="why-list">
        <div><b>Без входа в аккаунт — никак.</b><span>WhatsApp показывает «в сети» только тем, кто вошёл в свой аккаунт, и только если человек это не скрыл. Со стороны, «просто по номеру», статус не виден никому.</span></div>
        <div><b>Через ваш номер — риск бана.</b><span>Для этого нужен неофициальный клиент WhatsApp. WhatsApp находит такие клиенты и блокирует номера, иногда навсегда. Рисковать вашим номером мы не будем.</span></div>
      </div>
    </div></div></div>`;
  const back = $('#msgr-back');
  if (back) back.onclick = slideOut;
}

/* ---------- Discord ---------- */
const DC_COLOR = '#5865f2';
const DC_PORTAL = 'https://discord.com/developers/applications';
const DC_STATES = {
  off: 'запуск…',
  no_token: 'бот не подключён',
  connecting: 'подключение к Discord…',
  ok: 'подключено',
  error: 'нет связи с Discord · переподключение…',
  bad_token: 'Discord не принял токен',
  no_intent: 'не включён Presence Intent'
};
const dcInvite = st => (st?.app_id ? `https://discord.com/oauth2/authorize?client_id=${encodeURIComponent(st.app_id)}&scope=bot&permissions=0` : '');
const dcIcon = (cls = '') => `<svg class="${cls}" style="color:${DC_COLOR}"><use href="#m-discord"/></svg>`;

/** What is wrong with the bot right now (or '' when it works). */
function dcProblem(st) {
  if (!st?.has_token) return '';
  switch (st.state) {
    case 'bad_token': return 'Discord отклонил токен. Откройте портал разработчика → Bot → Reset Token, скопируйте новый токен и вставьте его сюда.';
    case 'no_intent': return 'В портале разработчика откройте Bot → Privileged Gateway Intents, включите Presence Intent и Server Members Intent и нажмите Save Changes. Затем нажмите «Сохранить» здесь.';
    case 'error': return 'Не удаётся связаться с Discord. Проверьте интернет — приложение переподключится само.';
    case 'ok': return st.guilds ? '' : 'Бот ещё не добавлен ни на один сервер. Нажмите «Пригласить бота» и выберите сервер, где есть люди, за которыми хотите наблюдать.';
    default: return '';
  }
}

async function showDiscord() {
  closeSwitch();
  $('#guest-banner').hidden = true;
  $('#count').textContent = '';
  let st = S.discState || {};
  try { st = await invoke('discord_status'); } catch (e) { toast(errText(e), 'err'); }
  if (S.msgr !== 'discord') return;
  S.discState = st;
  let list = [];
  if (st.has_token) { try { list = await invoke('discord_list'); } catch (e) { toast(errText(e), 'err'); } }
  if (S.msgr !== 'discord') return;
  S.targets.clear(); S.order = []; S.logs.clear();
  for (const t of list) { S.targets.set(t.id, t); S.order.push(t.id); }
  if (S.selected != null && !S.targets.has(S.selected)) S.selected = null;
  renderDiscordNet();
  renderList(true);
  if (S.selected != null) select(S.selected, S.tab);
  else if (S.order.length && !isNarrow()) select(S.order[0]);
  else renderDetail('full');
}

/** Connection line under the sidebar header (click → bot settings). */
function renderDiscordNet() {
  if (S.msgr !== 'discord') return;
  const n = $('#net'), st = S.discState || {};
  n.style.display = st.has_token ? '' : 'none';
  n.classList.remove('flood');
  n.style.setProperty('--flood-p', '0');
  const ok = st.state === 'ok';
  n.classList.toggle('down', !ok);
  n.classList.toggle('bad', st.state === 'bad_token' || st.state === 'no_intent');
  $('span', n).textContent = ok
    ? `${st.me ? st.me + ' · ' : ''}серверов: ${st.guilds || 0}`
    : DC_STATES[st.state] || DC_STATES.off;
  // The live/unknown wording of every row depends on the connection.
  S.order.forEach(id => updateItem(S.targets.get(id)));
  if (S.view === 'person' && S.targets.has(S.selected)) updateHead(S.targets.get(S.selected));
  if (S.selected == null && $('#dc-welcome')) renderDetail('full');
}

function discordWelcomeHtml() {
  const st = S.discState || {};
  if (!st.has_token) {
    return `<div class="welcome" id="dc-welcome"><div class="dc-hero">
      <div class="dc-logo">${dcIcon()}</div>
      <h2>Наблюдение в Discord</h2>
      <p>Нужен свой бот — каждый создаёт его для себя, бесплатно, примерно за 3 минуты. Бот видит статус людей на серверах, куда вы его пригласите.</p>
      <div class="dc-chips"><span><i class="c-on"></i>в сети</span><span><i class="c-idle"></i>неактивен</span><span><i class="c-dnd"></i>не беспокоить</span><span><i class="c-off"></i>не в сети</span></div>
      <div class="row-btns" style="justify-content:center">
        <button class="btn primary sm" id="w-guide">${ic('i-book')} Инструкция с картинками</button>
        <button class="btn ghost sm" id="w-bot">${ic('i-key')} У меня есть токен</button>
      </div></div></div>`;
  }
  const prob = dcProblem(st);
  return `<div class="welcome" id="dc-welcome"><div class="dc-hero">
    <div class="dc-logo">${dcIcon()}</div>
    <h2>${S.order.length ? 'Выберите человека слева' : 'Добавьте первого человека'}</h2>
    <p>${S.order.length ? 'Журнал входов и выходов из сети ведётся, пока бот подключён.' : 'Нажмите «Добавить» и вставьте ID пользователя Discord — человек ничего не узнает.'}</p>
    ${prob ? `<div class="dc-warn">${ic('i-alert')}<span>${esc(prob)}</span></div>` : ''}
    <div class="row-btns" style="justify-content:center">
      <button class="btn primary sm" id="w-add">${ic('i-plus')} Добавить человека</button>
      <button class="btn ghost sm" id="w-bot">${ic('i-key')} Бот и токен</button>
      <button class="btn ghost sm" id="w-guide">${ic('i-book')} Инструкция</button>
    </div></div></div>`;
}
function bindDiscordWelcome(el) {
  const a = $('#w-add', el); if (a) a.onclick = openAdd;
  const b = $('#w-bot', el); if (b) b.onclick = openDiscordBot;
  const g = $('#w-guide', el); if (g) g.onclick = () => openDiscordGuide(0);
}

/** Bot token dialog: connect, check state, invite, disconnect. */
function openDiscordBot() {
  const st = S.discState || {};
  const prob = dcProblem(st);
  const inv = dcInvite(st);
  const ok = st.state === 'ok';
  const m = modal(`<div class="m-head"><h3>Бот Discord</h3><button class="icon-btn" data-close>${ic('i-x')}</button></div>
    <div class="m-body">
      ${st.has_token ? `<div class="dc-card ${ok ? 'ok' : 'down'}">
        <div class="dc-logo sm">${dcIcon()}</div>
        <div><b>${esc(st.me || 'Ваш бот')}</b><small>${esc(DC_STATES[st.state] || '')}${ok ? ` · серверов: ${st.guilds || 0} · людей: ${st.targets || 0}` : ''}</small></div></div>
        ${prob ? `<div class="dc-warn">${ic('i-alert')}<span>${esc(prob)}</span></div>` : ''}` : `<p class="confirm-text" style="margin-bottom:10px">Вставьте токен своего бота. Ещё нет бота? Его можно создать за 3 минуты — смотрите инструкцию.</p>`}
      <div class="sec">${st.has_token ? 'Новый токен' : 'Токен бота'}</div>
      <form id="dc-f" autocomplete="off">
        <div class="pw-row"><input class="input mono" id="dc-token" type="password" placeholder="${st.has_token ? 'вставьте, чтобы заменить текущий' : 'MTA2…'}" spellcheck="false" autocomplete="off">
          <button type="button" class="icon-btn" id="dc-eye" title="Показать">${ic('i-eye')}</button></div>
        <p class="note-small">${ic('i-lock')} Токен хранится только на этом устройстве и уходит только в Discord. Никому его не показывайте — это как пароль от бота.</p>
        <div class="row-btns">
          <button type="button" class="btn ghost" id="dc-guide">${ic('i-book')} Инструкция</button>
          ${inv ? `<button type="button" class="btn ghost" id="dc-inv">${ic('i-plus')} Пригласить бота на сервер</button>` : ''}
        </div>
        <div class="btn-row" style="margin-top:16px">
          ${st.has_token ? `<button type="button" class="btn danger" id="dc-off">Отключить</button>` : ''}
          <button class="btn primary" id="dc-save" style="width:auto;min-width:130px">${st.has_token ? 'Сохранить' : 'Подключить'}</button>
        </div>
      </form>
    </div>`);
  const inp = $('#dc-token', m.el);
  setTimeout(() => inp.focus(), 60);
  $('#dc-eye', m.el).onclick = () => { inp.type = inp.type === 'password' ? 'text' : 'password'; };
  $('#dc-guide', m.el).onclick = () => { m.close(); openDiscordGuide(st.has_token ? 3 : 0); };
  const ib = $('#dc-inv', m.el); if (ib) ib.onclick = () => invoke('open_url', { url: inv });
  const apply = res => { S.discState = res; if (S.msgr === 'discord') showDiscord(); };
  $('#dc-f', m.el).onsubmit = e => {
    e.preventDefault();
    const token = inp.value.trim();
    if (!token) {
      if (st.has_token && st.state !== 'no_intent') { shake(inp); return; }
      // Same token again: just reconnect (e.g. after enabling the intent).
    }
    busy($('#dc-save', m.el), async () => {
      try {
        const res = await invoke(token ? 'discord_set_token' : 'discord_reconnect', token ? { token } : {});
        m.close();
        toast(token ? 'Бот подключён' : 'Переподключаемся…', 'ok');
        apply(res);
        if (token && !(res?.guilds)) setTimeout(() => openDiscordGuide(3), 300);
      } catch (err) { shake(inp); toast(errText(err), 'err'); }
    });
  };
  const off = $('#dc-off', m.el);
  if (off) off.onclick = async () => {
    if (!(await confirmDlg('Отключить бота?', 'Наблюдение в Discord остановится. Список людей и журналы сохранятся.', 'Отключить'))) return;
    try { apply(await invoke('discord_set_token', { token: '' })); m.close(); toast('Бот отключён', 'ok'); }
    catch (err) { toast(errText(err), 'err'); }
  };
}

function openAddDiscord() {
  const st = S.discState || {};
  if (!st.has_token) { toast('Сначала подключите бота Discord'); openDiscordBot(); return; }
  const m = modal(`<div class="m-head"><h3>Добавить из Discord</h3><button class="icon-btn" data-close>${ic('i-x')}</button></div>
    <div class="m-body">
      <div class="sec">ID пользователя Discord</div>
      <form class="add-row" id="add-f"><input class="input mono" id="add-q" placeholder="например 412345678901234567" autocomplete="off" spellcheck="false">
        <button class="btn primary" title="Добавить">${ic('i-plus')}</button></form>
      <div class="search-hint">${ic('i-search')}Человек должен быть на сервере, куда приглашён ваш бот. Он не получит никаких уведомлений.</div>
      <div class="dc-steps">
        <div><b>1</b><span>В Discord: <i>Настройки → Расширенные</i> → включите <i>«Режим разработчика»</i>.</span></div>
        <div><b>2</b><span>Нажмите правой кнопкой на человека (на телефоне — откройте профиль → <i>⋯</i>) → <i>«Копировать ID пользователя»</i>.</span></div>
        <div><b>3</b><span>Вставьте ID сюда и нажмите <i>+</i>.</span></div>
      </div>
      <button class="link-btn" id="add-guide">${ic('i-book')} Подробная инструкция с картинками</button>
    </div>`);
  const q = $('#add-q', m.el);
  setTimeout(() => q.focus(), 50);
  $('#add-guide', m.el).onclick = () => { m.close(); openDiscordGuide(4); };
  $('#add-f', m.el).onsubmit = e => {
    e.preventDefault();
    const v = q.value.trim();
    if (!v) { shake(q); return; }
    busy($('#add-f button', m.el), async () => {
      try { onAdded(await invoke('discord_add', { query: v }), true); q.value = ''; m.close(); }
      catch (err) { shake(q); toast(errText(err), 'err'); }
    });
  };
}

/* Illustrated, in-app guide: how to create your own Discord bot. */
const GUIDE_ART = {
  // 1. Developer portal → New Application
  app: `<svg viewBox="0 0 360 200" class="g-art"><g class="g-win"><rect x="20" y="14" width="320" height="172" rx="12"/></g>
    <rect class="g-bar" x="20" y="14" width="320" height="26" rx="12"/><rect class="g-bar" x="20" y="28" width="320" height="12"/>
    <circle class="g-dot" cx="36" cy="27" r="3.5"/><circle class="g-dot" cx="48" cy="27" r="3.5"/><circle class="g-dot" cx="60" cy="27" r="3.5"/>
    <rect class="g-url" x="78" y="20" width="200" height="14" rx="7"/><text class="g-t xs" x="88" y="30.5">discord.com/developers/applications</text>
    <text class="g-t h" x="40" y="66">Applications</text>
    <g class="g-pulse"><rect class="g-acc" x="232" y="52" width="92" height="22" rx="6"/><text class="g-t w" x="244" y="67">New Application</text></g>
    <rect class="g-line" x="40" y="88" width="120" height="8" rx="4"/><rect class="g-line" x="40" y="102" width="80" height="8" rx="4"/>
    <g class="g-pop"><rect class="g-card" x="92" y="112" width="176" height="62" rx="9"/>
      <text class="g-t xs" x="104" y="129">NAME</text><rect class="g-input" x="104" y="134" width="152" height="16" rx="4"/>
      <text class="g-t s" x="110" y="146">Online Eye</text><rect class="g-acc" x="206" y="155" width="50" height="13" rx="4"/><text class="g-t w xs" x="216" y="164.5">Create</text></g>
    <g transform="translate(296 66)"><path class="g-cursor" d="M0 0 L0 16 L4.5 12 L7.5 19 L10 18 L7 11 L13 11 Z"/></g></svg>`,
  // 2. Bot → Privileged Gateway Intents
  intent: `<svg viewBox="0 0 360 200" class="g-art"><g class="g-win"><rect x="20" y="14" width="320" height="172" rx="12"/></g>
    <rect class="g-side" x="20" y="14" width="92" height="172" rx="12"/><rect class="g-side" x="96" y="14" width="16" height="172"/>
    <text class="g-t xs" x="32" y="40">General</text><text class="g-t xs" x="32" y="58">Installation</text><text class="g-t xs" x="32" y="76">OAuth2</text>
    <rect class="g-acc" x="28" y="84" width="76" height="18" rx="5"/><text class="g-t w xs" x="34" y="96">Bot</text>
    <text class="g-t xs" x="32" y="118">Emojis</text>
    <text class="g-t s b" x="128" y="42">Privileged Gateway Intents</text>
    <g class="g-pulse"><rect class="g-hl" x="122" y="54" width="206" height="30" rx="7"/></g>
    <text class="g-t s" x="132" y="73">Presence Intent</text><rect class="g-on" x="290" y="62" width="28" height="14" rx="7"/><circle class="g-knob" cx="311" cy="69" r="5"/>
    <text class="g-t s" x="132" y="105">Server Members Intent</text><rect class="g-on" x="290" y="94" width="28" height="14" rx="7"/><circle class="g-knob" cx="311" cy="101" r="5"/>
    <text class="g-t s m" x="132" y="135">Message Content Intent</text><rect class="g-offsw" x="290" y="124" width="28" height="14" rx="7"/><circle class="g-knob" cx="297" cy="131" r="5"/>
    <rect class="g-ok" x="246" y="156" width="80" height="18" rx="5"/><text class="g-t w xs" x="256" y="168">Save Changes</text></svg>`,
  // 3. Reset Token → Copy → paste into Online Eye
  token: `<svg viewBox="0 0 360 200" class="g-art"><g class="g-win"><rect x="20" y="14" width="214" height="140" rx="12"/></g>
    <text class="g-t s b" x="36" y="42">Bot</text><text class="g-t xs" x="36" y="64">TOKEN</text>
    <rect class="g-input" x="36" y="70" width="182" height="20" rx="5"/><text class="g-t s mono" x="44" y="84">••••••••••••••••••••</text>
    <rect class="g-btn2" x="36" y="100" width="74" height="20" rx="5"/><text class="g-t xs" x="46" y="113.5">Reset Token</text>
    <g class="g-pulse"><rect class="g-acc" x="118" y="100" width="48" height="20" rx="5"/><text class="g-t w xs" x="131" y="113.5">Copy</text></g>
    <path class="g-arrow" d="M178 128 C 220 150, 230 160, 248 162"/><path class="g-arrowhead" d="M244 156 L252 162 L243 167"/>
    <g class="g-win"><rect x="200" y="132" width="146" height="58" rx="10"/></g>
    <text class="g-t xs" x="212" y="148">Online Eye · Бот Discord</text>
    <rect class="g-input" x="212" y="154" width="122" height="14" rx="4"/><text class="g-t xs mono" x="218" y="164">MTA2…вставлено</text>
    <rect class="g-ok" x="276" y="172" width="58" height="12" rx="4"/><text class="g-t w xs" x="283" y="181">Подключить</text>
    <g class="g-pop"><rect class="g-shield" x="268" y="22" width="70" height="80" rx="10"/><path class="g-lock" d="M290 58 v-8 a13 13 0 0 1 26 0 v8"/><rect class="g-acc" x="284" y="58" width="38" height="28" rx="5"/></g></svg>`,
  // 4. Invite the bot to a server
  invite: `<svg viewBox="0 0 360 200" class="g-art">
    <g class="g-win"><rect x="20" y="40" width="120" height="96" rx="12"/></g>
    <text class="g-t xs" x="32" y="60">Online Eye</text><rect class="g-line" x="32" y="70" width="80" height="6" rx="3"/><rect class="g-line" x="32" y="81" width="60" height="6" rx="3"/>
    <g class="g-pulse"><rect class="g-acc" x="32" y="96" width="96" height="22" rx="6"/><text class="g-t w xs" x="40" y="110.5">Пригласить бота</text></g>
    <path class="g-arrow" d="M144 88 C 168 88, 170 88, 192 88"/><path class="g-arrowhead" d="M187 82 L195 88 L187 94"/>
    <g class="g-win"><rect x="200" y="14" width="140" height="172" rx="12"/></g>
    <circle class="g-acc" cx="270" cy="44" r="14"/><text class="g-t xs" x="226" y="76">Добавить на сервер</text>
    <rect class="g-input" x="214" y="84" width="112" height="22" rx="5"/><circle class="g-srv" cx="226" cy="95" r="6"/><text class="g-t xs" x="238" y="98.5">Мой сервер</text><path class="g-chev" d="M312 92 l4 4 l4 -4"/>
    <rect class="g-line" x="214" y="116" width="90" height="6" rx="3"/><rect class="g-line" x="214" y="128" width="70" height="6" rx="3"/>
    <g class="g-pulse"><rect class="g-acc" x="214" y="152" width="112" height="22" rx="6"/><text class="g-t w xs" x="248" y="166.5">Authorize</text></g></svg>`,
  // 5. Developer Mode → Copy User ID
  id: `<svg viewBox="0 0 360 200" class="g-art">
    <g class="g-win"><rect x="20" y="20" width="150" height="160" rx="12"/></g>
    <text class="g-t xs" x="34" y="42">Настройки → Расширенные</text>
    <g class="g-pulse"><rect class="g-hl" x="30" y="52" width="130" height="30" rx="7"/></g>
    <text class="g-t xs" x="38" y="71">Режим разработчика</text><rect class="g-on" x="128" y="60" width="24" height="13" rx="6.5"/><circle class="g-knob" cx="146" cy="66.5" r="4.5"/>
    <rect class="g-line" x="38" y="98" width="100" height="6" rx="3"/><rect class="g-line" x="38" y="112" width="80" height="6" rx="3"/><rect class="g-line" x="38" y="126" width="110" height="6" rx="3"/>
    <g class="g-win"><rect x="190" y="20" width="150" height="160" rx="12"/></g>
    <circle class="g-avatar" cx="216" cy="46" r="13"/><text class="g-t s b" x="236" y="44">Друг</text><text class="g-t xs m" x="236" y="57">@friend</text>
    <rect class="g-card" x="204" y="72" width="124" height="98" rx="8"/>
    <text class="g-t xs" x="214" y="90">Профиль</text><text class="g-t xs" x="214" y="108">Упомянуть</text><text class="g-t xs" x="214" y="126">Написать</text>
    <g class="g-pulse"><rect class="g-acc" x="208" y="136" width="116" height="22" rx="5"/><text class="g-t w xs" x="214" y="150.5">Копировать ID пользователя</text></g>
    <g transform="translate(304 150)"><path class="g-cursor" d="M0 0 L0 16 L4.5 12 L7.5 19 L10 18 L7 11 L13 11 Z"/></g></svg>`
};

function openDiscordGuide(start = 0) {
  const st = S.discState || {};
  const inv = dcInvite(st);
  const steps = [
    { art: 'app', title: 'Создайте приложение',
      text: `Откройте <b>портал разработчика Discord</b> и войдите своим аккаунтом Discord. Нажмите <b>New Application</b>, введите любое имя — например «Online Eye», — согласитесь с правилами и нажмите <b>Create</b>.`,
      act: `<button class="btn ghost sm" data-open="${DC_PORTAL}">${ic('i-link')} Открыть портал разработчика</button>`,
      note: 'Это бесплатно. Портал откроется в браузере — потом возвращайтесь сюда.' },
    { art: 'intent', title: 'Включите Presence Intent',
      text: `В меню слева выберите <b>Bot</b>. Пролистайте до раздела <b>Privileged Gateway Intents</b> и включите <b>Presence Intent</b> и <b>Server Members Intent</b>. Нажмите <b>Save Changes</b>.`,
      note: 'Без Presence Intent Discord не сообщает боту, кто в сети, — это главное, что нужно не забыть.' },
    { art: 'token', title: 'Скопируйте токен бота',
      text: `На той же странице <b>Bot</b> нажмите <b>Reset Token</b>, подтвердите и нажмите <b>Copy</b>. Вставьте токен в Online Eye — кнопка ниже.`,
      act: `<button class="btn primary sm" data-g="bot">${ic('i-key')} ${st.has_token ? 'Бот и токен' : 'Вставить токен'}</button>`,
      note: 'Токен — это пароль от бота. Online Eye хранит его только на вашем устройстве. Никому его не отправляйте.' },
    { art: 'invite', title: 'Пригласите бота на сервер',
      text: `Бот видит статус только тех людей, кто состоит с ним на одном сервере. Нажмите <b>«Пригласить бота»</b>, выберите сервер, где есть нужные люди, и нажмите <b>Authorize</b>.`,
      act: inv ? `<button class="btn primary sm" data-open="${inv}">${ic('i-plus')} Пригласить бота на сервер</button>`
        : `<span class="g-wait">${ic('i-alert')} Кнопка появится, когда бот подключится (шаг 3).</span>`,
      note: 'Пригласить бота может тот, у кого есть право «Управлять сервером». Проще всего — свой сервер, куда вы зовёте друзей, или попросить админа.' },
    { art: 'id', title: 'Добавьте людей по ID',
      text: `В Discord откройте <b>Настройки → Расширенные</b> и включите <b>«Режим разработчика»</b>. Затем правой кнопкой по человеку (на телефоне — профиль → <b>⋯</b>) → <b>«Копировать ID пользователя»</b>. В Online Eye нажмите <b>+</b> и вставьте ID.`,
      act: st.has_token ? `<button class="btn primary sm" data-g="add">${ic('i-plus')} Добавить человека</button>` : '',
      note: 'Готово! Online Eye ведёт журнал «в сети / неактивен / не беспокоить / не в сети», строит графики и присылает уведомления.' }
  ];
  let i = Math.max(0, Math.min(steps.length - 1, start));
  const m = modal(`<div class="m-head"><h3>${dcIcon('g-head-ic')} Как подключить Discord</h3><button class="icon-btn" data-close>${ic('i-x')}</button></div>
    <div class="m-body guide">
      <div class="g-view"><div class="g-track" id="g-track">${steps.map((s, k) => `<section class="g-step" data-k="${k}">
        <div class="g-art-wrap">${GUIDE_ART[s.art]}</div>
        <div class="g-num">Шаг ${k + 1} из ${steps.length}</div>
        <h4>${s.title}</h4><p>${s.text}</p>
        ${s.act ? `<div class="g-act">${s.act}</div>` : ''}
        <p class="note-small">${s.note}</p></section>`).join('')}</div></div>
      <div class="g-nav"><button class="btn ghost sm" id="g-prev">${ic('i-back')} Назад</button>
        <div class="g-dots">${steps.map((_, k) => `<button data-k="${k}" aria-label="Шаг ${k + 1}"></button>`).join('')}</div>
        <button class="btn primary sm" id="g-next">Далее</button></div>
    </div>`, 'guide-modal');
  const track = $('#g-track', m.el);
  const go = k => {
    i = Math.max(0, Math.min(steps.length - 1, k));
    track.style.transform = `translateX(${-100 * i}%)`;
    $$('.g-step', m.el).forEach((s, n) => s.classList.toggle('cur', n === i));
    $$('.g-dots button', m.el).forEach((d, n) => d.classList.toggle('sel', n === i));
    $('#g-prev', m.el).style.visibility = i ? 'visible' : 'hidden';
    $('#g-next', m.el).textContent = i === steps.length - 1 ? 'Готово' : 'Далее';
  };
  $('#g-prev', m.el).onclick = () => go(i - 1);
  $('#g-next', m.el).onclick = () => (i === steps.length - 1 ? m.close() : go(i + 1));
  $('.g-dots', m.el).onclick = e => { const d = e.target.closest('button'); if (d) go(Number(d.dataset.k)); };
  m.el.addEventListener('click', e => {
    const b = e.target.closest('[data-g]');
    if (!b) return;
    m.close();
    if (b.dataset.g === 'bot') openDiscordBot();
    else if (b.dataset.g === 'add') openAddDiscord();
  });
  const onKey = e => {
    if (e.key === 'ArrowRight') go(i + 1);
    else if (e.key === 'ArrowLeft') go(i - 1);
  };
  document.addEventListener('keydown', onKey);
  m.onClose(() => document.removeEventListener('keydown', onKey));
  // Swipe between steps on touch screens.
  let sx = null, sy = 0;
  track.addEventListener('touchstart', e => { sx = e.touches[0].clientX; sy = e.touches[0].clientY; }, { passive: true });
  track.addEventListener('touchend', e => {
    if (sx == null) return;
    const dx = e.changedTouches[0].clientX - sx, dy = e.changedTouches[0].clientY - sy;
    sx = null;
    if (Math.abs(dx) > 50 && Math.abs(dx) > Math.abs(dy) * 1.5) go(i + (dx < 0 ? 1 : -1));
  }, { passive: true });
  requestAnimationFrame(() => { track.style.transition = 'none'; go(i); void track.offsetWidth; track.style.transition = ''; });
}

function toast(text, kind = '') {
  const el = document.createElement('div');
  el.className = `toast ${kind}`;
  el.textContent = text;
  $('#toasts').append(el);
  setTimeout(() => { el.classList.add('out'); setTimeout(() => el.remove(), 260); }, 3600);
}
const errText = e => (typeof e === 'string' ? e : e?.message || 'Неизвестная ошибка');

function modal(html, cls = '') {
  const bd = document.createElement('div');
  bd.className = 'backdrop';
  bd.innerHTML = `<div class="modal ${cls}">${html}</div>`;
  document.body.append(bd);
  const onKey = e => { if (e.key === 'Escape') { e.stopPropagation(); close(); } };
  const handlers = [];
  function close() {
    if (bd.classList.contains('out')) return;
    bd.classList.add('out');
    document.removeEventListener('keydown', onKey, true);
    handlers.forEach(f => f());
    setTimeout(() => bd.remove(), 190);
  }
  document.addEventListener('keydown', onKey, true);
  bd.addEventListener('mousedown', e => { if (e.target === bd) close(); });
  $$('[data-close]', bd).forEach(b => (b.onclick = close));
  return { el: bd, close, onClose: f => handlers.push(f) };
}

function confirmDlg(title, text, ok, danger = true) {
  return new Promise(res => {
    const m = modal(`<div class="m-head"><h3>${esc(title)}</h3></div>
      <div class="m-body"><p class="confirm-text">${esc(text)}</p>
      <div class="btn-row"><button class="btn ghost" data-no>Отмена</button><button class="btn ${danger ? 'danger' : 'primary'}" data-yes>${esc(ok)}</button></div></div>`);
    let done = false;
    const fin = v => { if (!done) { done = true; res(v); m.close(); } };
    $('[data-no]', m.el).onclick = () => fin(false);
    $('[data-yes]', m.el).onclick = () => fin(true);
    m.onClose(() => fin(false));
  });
}

async function busy(btn, fn) {
  const html = btn.innerHTML;
  btn.disabled = true;
  btn.innerHTML = '<span class="spin"></span>';
  try { return await fn(); }
  finally { if (btn.isConnected) { btn.disabled = false; btn.innerHTML = html; } }
}
function shake(input) {
  input.classList.remove('shake'); void input.offsetWidth; input.classList.add('shake');
  setTimeout(() => input.classList.remove('shake'), 450);
}
function showScreen(id) { $$('.screen').forEach(s => s.classList.toggle('active', s.id === id)); }

/* ---------- tooltip ---------- */
const tipEl = () => $('#tip');
function showTip(html, x, y) {
  const t = tipEl();
  t.innerHTML = html;
  t.classList.add('on');
  const r = t.getBoundingClientRect();
  let left = x + 14, top = y - r.height - 12;
  if (left + r.width > innerWidth - 8) left = x - r.width - 14;
  if (top < 8) top = y + 16;
  t.style.left = Math.max(8, left) + 'px';
  t.style.top = top + 'px';
}
function hideTip() { tipEl().classList.remove('on'); }

/* ---------- boot ---------- */
async function boot() {
  if (window.__TAURI__) {
    invoke = window.__TAURI__.core.invoke;
    listen = window.__TAURI__.event.listen;
  } else {
    const m = await import('./mock.js');
    invoke = m.invoke; listen = m.listen;
  }
  await listen('status', e => { if (S.msgr === 'telegram') onStatus(e.payload); });
  await listen('log', e => { if (S.msgr === 'telegram') onLog(e.payload); });
  await listen('net', e => setNet(e.payload.connected, e.payload.flood, e.payload.flood_until));
  await listen('auth', e => applyState(e.payload));
  await listen('avatar', e => { if (S.msgr === 'telegram') setAvatar(e.payload.id, e.payload.data); });
  await listen('targets', () => { if (S.stage === 'ready' && S.msgr === 'telegram') loadTelegram(); });
  await listen('synced', async e => {
    if (S.msgr !== 'telegram') return;
    const ids = e.payload.ids || [];
    if (S.view === 'person' && ids.includes(S.selected)) {
      try { S.logs.set(S.selected, await invoke('get_log', { id: S.selected })); S.keys = null; renderDetail('full'); } catch { /* ignore */ }
    } else ids.forEach(id => S.logs.delete(id));
  });
  // Discord live events (only act when the Discord tab is open).
  await listen('discord_status', e => { if (S.msgr === 'discord') onStatus(e.payload); });
  await listen('discord_log', e => { if (S.msgr === 'discord') onLog(e.payload); });
  await listen('discord_targets', () => { if (S.msgr === 'discord' && S.stage === 'ready') showDiscord(); });
  await listen('discord', e => { S.discState = { ...(S.discState || {}), ...e.payload }; if (S.msgr === 'discord') renderDiscordNet(); });

  $('#tb-min').onclick = () => invoke('win_minimize');
  $('#tb-max').onclick = () => invoke('win_maximize');
  $('#tb-full').onclick = toggleFull;
  $('#tb-close').onclick = () => invoke('win_close');
  $('#btn-add').onclick = openAdd;
  $('#btn-settings').onclick = openSettings;
  $('#btn-archive').onclick = openArchive;
  $('#net').onclick = () => { if (S.msgr === 'discord') openDiscordBot(); };
  $('#guest-login').onclick = guestLogin;
  $('#list').addEventListener('click', e => {
    const it = e.target.closest('.t-item');
    if (it) select(Number(it.dataset.id));
  });
  window.addEventListener('popstate', () => document.body.classList.remove('show-detail'));
  document.addEventListener('click', e => {
    const a = e.target.closest('[data-open]');
    if (a) { e.preventDefault(); invoke('open_url', { url: a.dataset.open }); }
  });
  document.addEventListener('contextmenu', e => { if (!e.target.closest('input')) e.preventDefault(); });
  document.addEventListener('keydown', e => {
    if (e.key === 'F11') { e.preventDefault(); toggleFull(); }
    else if (e.key === 'Escape' && S.full && !$('.backdrop')) toggleFull();
  });
  const fg = () => invoke('set_foreground', { on: !document.hidden }).catch(() => {});
  document.addEventListener('visibilitychange', fg);
  window.addEventListener('focus', fg);
  let rz;
  new ResizeObserver(() => { clearTimeout(rz); rz = setTimeout(() => { if (S.tab === 'history' && $('#h-days')) drawCharts(false); }, 150); }).observe($('#detail'));

  applyState(await invoke('get_state'));
  setInterval(tick, 1000);
}

async function toggleFull() {
  if (S.platform === 'android') return;
  S.full = await invoke('win_fullscreen');
  document.body.classList.toggle('is-full', S.full);
}

function applyState(st) {
  S.platform = st.platform;
  S.me = st.me;
  S.guest = !!st.guest;
  S.hasApi = !!st.has_api;
  S.settings = st.settings || {};
  S.version = st.version || '';
  S.customSound = !!st.custom_sound;
  if (st.phone) S.phone = st.phone;
  S.hint = st.hint || '';
  document.body.classList.toggle('mobile', st.platform === 'android');
  setTheme(S.settings.theme);
  if (st.stage === 'ready') showHome();
  else renderAuth(st.stage);
}

/* ---------- auth ---------- */
const guestBlock = () => (S.guest
  ? `<div class="row-links"><a class="link" id="l-stay">← Остаться в гостевом режиме</a><span></span></div>`
  : `<div class="guest-or">или</div><button type="button" class="btn ghost wide" id="l-guest">${ic('i-user')} Продолжить как гость</button>`);

const STEPS = {
  api: () => `<form class="step" id="f">
    <ol>
      <li>Откройте <a class="link" data-open="https://my.telegram.org/apps">my.telegram.org</a> и войдите по номеру</li>
      <li>«API development tools» → создайте приложение (название любое)</li>
      <li>Скопируйте <b>api_id</b> и <b>api_hash</b> сюда</li>
    </ol>
    <label class="field"><span>API ID</span><input class="input mono" name="id" inputmode="numeric" autocomplete="off" required></label>
    <label class="field"><span>API Hash</span><input class="input mono" name="hash" autocomplete="off" spellcheck="false" required></label>
    <button class="btn primary">Далее ${ic('i-arrow')}</button>
    <p class="note">Ключ хранится только на этом устройстве. Делается один раз.</p>
    ${guestBlock()}
  </form>`,
  phone: () => `<form class="step" id="f">
    <label class="field"><span>Номер телефона Telegram</span><input class="input" name="phone" type="tel" placeholder="+7 999 123-45-67" value="${esc(S.phone)}" autocomplete="tel" required></label>
    <button class="btn primary">Получить код</button>
    <p class="note">Код подтверждения придёт в ваш Telegram — в чат от официального аккаунта «Telegram».</p>
    ${guestBlock()}
    <div class="row-links"><span></span><a class="link" id="l-api">Сменить API-ключ</a></div>
  </form>`,
  code: () => `<form class="step" id="f">
    <p class="note" style="margin:0 0 14px">Откройте Telegram: код отправлен на <b>${esc(S.phone)}</b></p>
    <input class="input code mono" name="code" inputmode="numeric" maxlength="8" autocomplete="one-time-code" required>
    <div style="height:12px"></div>
    <button class="btn primary">Подтвердить</button>
    <div class="row-links"><a class="link" id="l-back">← Изменить номер</a><a class="link" id="l-resend">Отправить снова</a></div>
  </form>`,
  password: () => `<form class="step" id="f">
    <p class="note" style="margin:0 0 14px">Включена двухэтапная аутентификация. Введите облачный пароль Telegram.</p>
    <label class="field"><span>Облачный пароль${S.hint ? ` · подсказка: ${esc(S.hint)}` : ''}</span><input class="input" type="password" name="pw" autocomplete="current-password" required></label>
    <button class="btn primary">Войти</button>
    <div class="row-links"><a class="link" id="l-back">← Начать заново</a><span></span></div>
  </form>`
};

function renderAuth(stage) {
  if (!STEPS[stage]) stage = 'phone';
  S.stage = stage;
  document.body.classList.remove('show-detail');
  showScreen('auth');
  const root = $('#auth');
  if (!$('.auth-card', root)) {
    root.innerHTML = `<div class="auth-card"><svg class="auth-logo"><use href="#mask"/></svg>
      <h1>Online <b>Eye</b></h1><div class="sub">Вход через Telegram</div><div id="step-host"></div></div>`;
  }
  const host = $('#step-host');
  host.innerHTML = STEPS[stage]();
  const f = $('#f', host);
  const first = $('input', f);
  setTimeout(() => first && first.focus(), 60);
  const btn = $('button.primary', f);

  f.onsubmit = e => {
    e.preventDefault();
    busy(btn, async () => {
      try {
        if (stage === 'api') {
          const id = parseInt(f.id.value.trim(), 10);
          const hash = f.hash.value.trim();
          if (!id || !/^[0-9a-f]{32}$/i.test(hash)) { shake(id ? f.hash : f.id); throw 'Проверьте API ID и API Hash'; }
          await invoke('set_api', { apiId: id, apiHash: hash });
          S.hasApi = true;
          renderAuth('phone');
        } else if (stage === 'phone') {
          const digits = f.phone.value.replace(/\D/g, '');
          if (digits.length < 7) { shake(f.phone); throw 'Введите номер полностью, с кодом страны'; }
          const phone = '+' + digits;
          S.phone = phone;
          await invoke('send_code', { phone });
          renderAuth('code');
        } else if (stage === 'code') {
          const code = f.code.value.replace(/\D/g, '');
          if (code.length < 4) { shake(f.code); throw 'Введите код из Telegram'; }
          const r = await invoke('sign_in', { code });
          if (r.stage === 'password') { S.hint = r.hint || ''; renderAuth('password'); }
          else applyState(r);
        } else if (stage === 'password') {
          applyState(await invoke('check_password', { password: f.pw.value }));
        }
      } catch (err) {
        const inp = $('input', f);
        if (inp) shake(inp);
        toast(errText(err), 'err');
      }
    });
  };
  const on = (sel, fn) => { const el = $(sel, f); if (el) el.onclick = fn; };
  on('#l-back', async () => { await invoke('reset_login').catch(() => {}); renderAuth('phone'); });
  on('#l-api', () => renderAuth('api'));
  on('#l-stay', () => showHome());
  on('#l-guest', enterGuest);
  on('#l-resend', async () => {
    try { await invoke('send_code', { phone: S.phone }); toast('Код отправлен ещё раз', 'ok'); }
    catch (err) { toast(errText(err), 'err'); }
  });
}

async function enterGuest() {
  const ok = await confirmDlg('Гостевой режим',
    'Без входа можно искать людей по юзернейму и смотреть их профиль. Но Telegram показывает статус «в сети» только вошедшим пользователям, поэтому журнал в гостевом режиме не ведётся. Войти можно в любой момент — добавленные люди перенесутся сами.',
    'Продолжить как гость', false);
  if (!ok) return;
  try { applyState(await invoke('enter_guest')); }
  catch (e) { toast(errText(e), 'err'); }
}

function guestLogin() { renderAuth(S.hasApi ? 'phone' : 'api'); }

/* ---------- home ---------- */
async function showHome() {
  S.stage = 'ready';
  showScreen('home');
  if (msgrOf(S.msgr)[0] !== S.msgr) S.msgr = 'telegram';
  renderSwitch();
  document.body.classList.toggle('other-msgr', isInfoMsgr(S.msgr));
  applyMsgrTheme(S.msgr);
  $('#btn-archive').style.display = S.msgr === 'telegram' && !S.guest ? '' : 'none';
  if (S.msgr === 'discord') return showDiscord();
  if (S.msgr !== 'telegram') return renderOtherMsgr(S.msgr);
  return loadTelegram();
}

/** Telegram people list + detail (also used when switching back to Telegram). */
async function loadTelegram() {
  $('#guest-banner').hidden = !S.guest;
  $('#net').style.display = S.guest ? 'none' : '';
  $('#net').classList.remove('bad');
  renderNet();
  let list = [];
  try { list = await invoke('list_targets'); } catch (e) { toast(errText(e), 'err'); }
  if (S.msgr !== 'telegram') return;
  S.targets.clear(); S.order = []; S.logs.clear();
  for (const t of list) { S.targets.set(t.id, t); S.order.push(t.id); }
  if (S.selected && !S.targets.has(S.selected) && !S.archive.has(S.selected)) S.selected = null;
  renderList(true);
  if (S.view === 'archive' && !S.guest) openArchive();
  else if (!S.selected && S.order.length && !isNarrow()) select(S.order[0]);
  else if (S.selected) select(S.selected, S.tab);
  else renderDetail('full');
}

let floodUntil = 0, floodTotal = 0;
function setNet(on, flood, until) {
  S.net = on;
  floodUntil = until || (flood ? Date.now() + flood * 1000 : 0);
  floodTotal = floodUntil ? Math.max(1000, floodUntil - Date.now()) : 0;
  renderNet();
}
const fmtLeft = s => (s < 60 ? `${s} с` : `${Math.floor(s / 60)}:${pad(s % 60)}`);
/** Connection line; while Telegram asks for a pause it counts down and then disappears. */
function renderNet() {
  const n = $('#net');
  if (!n || S.msgr !== 'telegram') return;
  const left = Math.ceil((floodUntil - Date.now()) / 1000);
  const flooding = floodUntil > 0 && left > 0;
  if (!flooding) floodUntil = 0;
  n.classList.toggle('down', !S.net && !flooding);
  n.classList.toggle('flood', flooding);
  $('span', n).textContent = flooding ? `Telegram просит паузу · ещё ${fmtLeft(left)}` : S.net ? 'подключено' : 'переподключение…';
  n.style.setProperty('--flood-p', flooding ? String(Math.max(0, Math.min(1, (floodUntil - Date.now()) / floodTotal))) : '0');
}

const kind = t => t?.status?.kind || 'unknown';
const DISCORD_FINE = { online: 'в сети', idle: 'неактивен', dnd: 'не беспокоить' };
function subHtml(t, tracked = true) {
  const st = t.status || {};
  // Discord statuses carry a fine state in `d` and have no "last seen" time.
  if (st.d !== undefined) {
    if (st.kind === 'online') return DISCORD_FINE[st.d] || 'в сети';
    if (st.kind === 'offline') return t.reg ? esc('был(а) ' + fmtAgo(t.reg)) : 'не в сети';
    return S.discState?.state === 'ok' ? 'нет общего сервера с ботом' : 'ждём подключения…';
  }
  switch (st.kind) {
    case 'online': return 'в сети';
    case 'offline': return esc('был(а) ' + fmtAgo(st.last_seen));
    case 'hidden': return `<s>${HIDDEN_TG[st.hidden] || 'скрыто'}</s>` + (tracked ? ` <span class="reg">· ${t.reg ? 'зафикс. ' + esc(fmtAgo(t.reg)) : 'нет записей'}</span>` : '');
    case 'guest': return 'статус после входа';
    default: return 'обновление…';
  }
}
function avaHtml(t) {
  const img = t.avatar && /^data:image\//.test(t.avatar) ? `<img src="${t.avatar}" alt="">` : esc(initials(t.name));
  return `<div class="ava" style="--h:${hue(t.id)}">${img}<span class="dot"></span></div>`;
}
// Discord "idle"/"dnd" are online too, but get their own dot colour.
const fineCls = t => (kind(t) === 'online' && (t.status?.d === 'idle' || t.status?.d === 'dnd') ? ' st-' + t.status.d : '');
const itemCls = t => (kind(t) === 'online' ? 'online' + fineCls(t) : kind(t) === 'hidden' || kind(t) === 'guest' ? 'hidden-st' : '');
function itemHtml(t, i, anim) {
  return `<button class="t-item ${itemCls(t)} ${S.view === 'person' && S.selected === t.id ? 'sel' : ''}" data-id="${t.id}" style="--i:${i}${anim ? '' : ';animation:none'}">
    ${avaHtml(t)}<div class="t-meta"><div class="t-name">${esc(t.name)}</div><div class="t-sub">${subHtml(t)}</div></div></button>`;
}
function renderList(stagger, freshId) {
  const el = $('#list');
  $('#count').textContent = S.order.length ? ` ${S.order.length}` : '';
  if (!S.order.length) {
    el.innerHTML = S.msgr === 'discord'
      ? `<div class="empty-list">${dcIcon()}<div>${S.discState?.has_token ? 'Пока никого нет.<br>Нажмите <b>+</b> и вставьте ID пользователя Discord.' : 'Подключите своего бота,<br>чтобы наблюдать в Discord.'}</div></div>`
      : `<div class="empty-list"><svg><use href="#mask"/></svg><div>Пока никого нет.<br>Нажмите <b>+</b>, чтобы найти человека${S.guest ? ' по юзернейму' : ''}.</div></div>`;
    return;
  }
  el.innerHTML = S.order.map((id, i) => itemHtml(S.targets.get(id), stagger ? i : 0, stagger || id === freshId)).join('');
}
function updateItem(t, flash) {
  const el = $(`.t-item[data-id="${t.id}"]`);
  if (!el) return;
  el.classList.toggle('online', kind(t) === 'online');
  el.classList.toggle('st-idle', fineCls(t) === ' st-idle');
  el.classList.toggle('st-dnd', fineCls(t) === ' st-dnd');
  el.classList.toggle('hidden-st', kind(t) === 'hidden' || kind(t) === 'guest');
  $('.t-sub', el).innerHTML = subHtml(t);
  if (flash) {
    el.style.animation = '';
    el.classList.remove('flash'); void el.offsetWidth; el.classList.add('flash');
  }
}
function setAvatar(id, data) {
  const t = S.targets.get(id);
  if (!t || !data || !/^data:image\//.test(data)) return;
  t.avatar = data;
  $$(`.t-item[data-id="${id}"] .ava, .d-head[data-id="${id}"] .ava`).forEach(a => {
    const dot = $('.dot', a);
    a.innerHTML = `<img src="${data}" alt="">`;
    if (dot) a.append(dot);
  });
}
function markSidebar() {
  $$('.t-item').forEach(e => e.classList.toggle('sel', S.view === 'person' && Number(e.dataset.id) === S.selected));
  $('#btn-archive').classList.toggle('accent', S.view === 'archive');
}
function slideIn() {
  if (isNarrow() && !document.body.classList.contains('show-detail')) {
    document.body.classList.add('show-detail');
    history.pushState({ d: 1 }, '');
  }
}
function slideOut() {
  if (history.state?.d) history.back(); else document.body.classList.remove('show-detail');
}

function personOf(id) {
  const t = S.targets.get(id);
  if (t) return t;
  if (S.msgr !== 'telegram') return null;
  const a = S.archive.get(id);
  return a ? { ...a, archived: true, status: { kind: 'unknown' } } : null;
}

async function select(id, tab = 'day') {
  if (!personOf(id)) return;
  S.view = 'person';
  S.selected = id;
  S.tab = tab;
  S.day = dayKey(Date.now());
  S.keys = null;
  S.histDays = 20;
  markSidebar();
  slideIn();
  const p = personOf(id);
  if (!p.guest && !S.logs.has(id)) {
    try { S.logs.set(id, await invoke(S.msgr === 'discord' ? 'discord_log' : 'get_log', { id })); }
    catch (e) { S.logs.set(id, []); toast(errText(e), 'err'); }
  }
  if (S.selected === id && S.view === 'person') renderDetail('full');
}

/* ---------- sessions & stats ---------- */
function buildSessions(events) {
  const out = [];
  let open = null;
  const close = (t, est) => { open.end = Math.max(t, open.start); open.est = !!est; out.push(open); open = null; };
  for (const e of events) {
    if (e.k === 'on') { if (open) close(e.t, true); open = { type: 's', start: e.t, end: null }; }
    else if (e.k === 'off') { if (open) close(e.t, e.est); }
    else if (e.k === 'seen') { if (open) close(e.t, false); else out.push({ type: 'b', start: e.t, end: e.t }); }
    else if (e.k === 'hidden') { if (open) close(e.t, true); out.push({ type: 'h', start: e.t, end: e.t, h: e.h }); }
  }
  if (open) out.push(open);
  return out;
}
const sEnd = s => (s.end == null ? Date.now() : s.end);
function daysOf(sessions) {
  const set = new Set([dayKey(Date.now())]);
  for (const s of sessions) {
    let d = dayStart(s.start);
    const end = sEnd(s);
    let guard = 0;
    while (d <= end && guard++ < 400) { set.add(dayKey(d)); d = nextDay(d); }
  }
  return [...set].sort().reverse();
}
function rangeBounds(events) {
  const today = dayStart(Date.now()), end = nextDay(today);
  const r = S.range;
  if (r.preset === 'all') return [events.length ? dayStart(events[0].t) : today, end];
  if (r.preset === 'custom' && r.from && r.to) {
    const a = keyStart(r.from), b = nextDay(keyStart(r.to));
    return a < b ? [a, b] : [b - DAY, a + DAY];
  }
  const n = Number(r.preset) || 7;
  return [addDays(today, -(n - 1)), end];
}
function rangeStats(sessions, a, b) {
  const byDay = new Map();
  const hourMs = Array(24).fill(0), hourN = Array(24).fill(0);
  const heatMs = Array.from({ length: 7 }, () => Array(24).fill(0));
  const heatN = Array.from({ length: 7 }, () => Array(24).fill(0));
  let total = 0, entries = 0, longest = 0, counted = 0;
  const de = k => { let e = byDay.get(k); if (!e) byDay.set(k, (e = { ms: 0, n: 0 })); return e; };
  for (const s of sessions) {
    if (s.type === 'h') continue;
    const st = s.start, en = sEnd(s);
    if (en < a || st >= b) continue;
    if (st >= a) {
      entries++;
      const d = new Date(st);
      hourN[d.getHours()]++;
      heatN[wdMon(d)][d.getHours()]++;
      de(dayKey(st)).n++;
    }
    if (s.type === 's') { longest = Math.max(longest, en - st); counted++; }
    let t = Math.max(st, a);
    const x1 = Math.min(en, b);
    total += Math.max(0, x1 - t);
    let guard = 0;
    while (t < x1 && guard++ < 100000) {
      const d = new Date(t);
      const h = new Date(d); h.setMinutes(60, 0, 0);
      const seg = Math.min(x1, h.getTime()) - t;
      if (seg <= 0) break;
      hourMs[d.getHours()] += seg;
      heatMs[wdMon(d)][d.getHours()] += seg;
      de(dayKey(t)).ms += seg;
      t += seg;
    }
  }
  return { byDay, hourMs, hourN, heatMs, heatN, total, entries, longest, counted };
}

/* ---------- detail ---------- */
function welcomeHtml() {
  return `<div class="welcome"><div><svg class="big"><use href="#mask"/></svg>
    <h2>${S.order.length ? 'Выберите человека слева' : 'Здесь пока пусто'}</h2>
    <div>Online Eye записывает каждый вход и выход из сети — бессрочно.</div>
    <div class="row-btns" style="justify-content:center">
      <button class="btn primary sm" id="w-add">${ic('i-plus')} Добавить человека</button>
      ${S.guest ? '' : `<button class="btn ghost sm" id="w-arch">${ic('i-archive')} Журналы и графики</button>`}
    </div></div></div>`;
}

function statusBlock(p) {
  const st = p.status || {};
  if (p.archived) {
    return `<div class="status-pill"><i></i><span>${p.reg ? 'в последний раз зафиксирован(а) ' + esc(fmtAgo(p.reg)) : 'записей нет'}</span></div>`;
  }
  if (st.kind === 'hidden') {
    return `<div class="st-hidden" title="Человек скрыл время захода в Telegram"><s>${HIDDEN_TG[st.hidden] || 'скрыто'}</s>
      <span>${p.reg ? 'Зафиксировано: ' + esc(fmtAgo(p.reg)) : 'Пока ни разу не зафиксирован(а) в сети'}</span></div>`;
  }
  if (st.d !== undefined && st.kind !== 'online') {
    const main = st.kind === 'offline' ? 'не в сети' : S.discState?.state === 'ok' ? 'нет общего сервера с ботом' : 'ждём подключения бота';
    return `<div class="status-pill"><i></i><span>${main}${p.reg ? ' · в последний раз ' + esc(fmtAgo(p.reg)) : ''}</span></div>`;
  }
  let txt = st.kind === 'guest' ? 'статус доступен после входа' : subHtml(p);
  if (st.kind === 'online' && st.since) {
    txt = (st.d && DISCORD_FINE[st.d] ? DISCORD_FINE[st.d] : 'в сети') + ` · ${fmtDur(Date.now() - st.since, false)}`;
  }
  return `<div class="status-pill ${st.kind === 'online' ? 'on' + fineCls(p) : ''}"><i></i><span>${txt}</span></div>`;
}

function renderDetail(mode) {
  const el = $('#detail');
  if (S.view === 'archive') return;
  const p = personOf(S.selected);
  if (!p && S.msgr === 'discord') {
    el.innerHTML = discordWelcomeHtml();
    bindDiscordWelcome(el);
    return;
  }
  if (!p) {
    el.innerHTML = welcomeHtml();
    const b = $('#w-add', el); if (b) b.onclick = openAdd;
    const a = $('#w-arch', el); if (a) a.onclick = openArchive;
    return;
  }
  if (mode === 'full' || !$('#d-head')) {
    S.keys = null;
    el.innerHTML = `<div class="d-wrap">
      <div class="d-head" data-id="${p.id}" id="d-head">
        <button class="icon-btn back-btn" id="d-back">${ic('i-back')}</button>
        ${avaHtml(p)}
        <div class="d-title"><h2>${esc(p.name)}${p.archived ? '<span class="badge">архив</span>' : ''}${p.guest ? '<span class="badge">гость</span>' : ''}</h2>
          <div class="uname">${p.username ? '@' + esc(p.username) : p.guest ? '' : 'ID ' + esc(String(p.did || p.id))}</div>
          <div id="d-status"></div></div>
        <div class="d-actions">
          ${!p.archived && !p.guest ? `<button class="icon-btn" id="d-bell"></button>` : ''}
          ${p.archived && p.username ? `<button class="icon-btn accent" id="d-readd" title="Снова наблюдать">${ic('i-plus')}</button>` : ''}
          ${!p.guest ? `<button class="icon-btn" id="d-clear" title="Очистить журнал">${ic('i-erase')}</button>` : ''}
          ${!p.archived ? `<button class="icon-btn" id="d-remove" title="Перестать наблюдать">${ic('i-trash')}</button>` : ''}
        </div>
      </div>
      ${p.guest ? '' : `<div class="seg tabs" id="d-tabs"><button data-tab="day" class="${S.tab === 'day' ? 'sel' : ''}">День</button><button data-tab="history" class="${S.tab === 'history' ? 'sel' : ''}">История и графики</button></div>`}
      <div id="d-body"></div>
    </div>`;
    bindHead(p);
  }
  updateHead(p);
  if (p.guest) return renderGuest(p);
  if (S.tab === 'history') renderHistory(mode === 'full' ? 'full' : 'still');
  else renderDay(mode === 'full' || !$('#d-log') ? 'full' : 'update');
}

function updateHead(p) {
  const h = $('#d-head');
  if (!h) return;
  h.classList.toggle('online', kind(p) === 'online');
  h.classList.toggle('st-idle', fineCls(p) === ' st-idle');
  h.classList.toggle('st-dnd', fineCls(p) === ' st-dnd');
  h.classList.toggle('hidden-st', kind(p) === 'hidden');
  $('#d-status').innerHTML = statusBlock(p);
}

function bindHead(p) {
  $('#d-back').onclick = slideOut;
  const tabs = $('#d-tabs');
  if (tabs) tabs.onclick = e => {
    const b = e.target.closest('button');
    if (!b || b.dataset.tab === S.tab) return;
    S.tab = b.dataset.tab;
    $$('button', tabs).forEach(x => x.classList.toggle('sel', x === b));
    S.keys = null;
    if (S.tab === 'history') renderHistory('full'); else renderDay('full');
  };
  const bell = $('#d-bell');
  if (bell) {
    refreshBell(p);
    bell.onclick = () => {
      if (S.msgr !== 'discord') return openAlerts(p);
      const on = p.notify === false; // toggle
      invoke('discord_set_notify', { id: p.id, on })
        .then(() => { p.notify = on; refreshBell(p); toast(on ? `Уведомлять, когда ${p.name} в сети` : 'Уведомления выключены', 'ok'); })
        .catch(e => toast(errText(e), 'err'));
    };
  }
  const rm = $('#d-remove');
  if (rm) rm.onclick = async () => {
    const txt = S.msgr === 'discord' ? `${p.name} будет убран(а) из списка Discord. Журнал удалится.`
      : p.guest ? `${p.name} будет убран(а) из списка.`
      : `${p.name} будет убран(а) из списка. Журнал останется в разделе «Журналы», пока вы его не очистите.`;
    if (!(await confirmDlg('Перестать наблюдать?', txt, 'Убрать'))) return;
    try {
      await invoke(S.msgr === 'discord' ? 'discord_remove' : 'remove_target', { id: p.id });
      S.targets.delete(p.id); S.order = S.order.filter(x => x !== p.id); S.logs.delete(p.id);
      S.selected = null;
      slideOut();
      renderList(false);
      renderDetail('full');
    } catch (e) { toast(errText(e), 'err'); }
  };
  const cl = $('#d-clear');
  if (cl) cl.onclick = async () => {
    if (!(await confirmDlg('Очистить журнал?', `Вся история для ${p.name} будет удалена без возможности восстановления.`, 'Очистить'))) return;
    try {
      const dc = S.msgr === 'discord';
      await invoke(dc ? 'discord_clear_log' : 'clear_log', { id: p.id });
      S.logs.set(p.id, p.archived ? [] : await invoke(dc ? 'discord_log' : 'get_log', { id: p.id }));
      if (p.archived) { S.archive.delete(p.id); S.selected = null; openArchive(); }
      else renderDetail('full');
      toast('Журнал очищен', 'ok');
    } catch (e) { toast(errText(e), 'err'); }
  };
  const re = $('#d-readd');
  if (re) re.onclick = async () => {
    try { const t = await invoke('add_target', { query: '@' + p.username }); onAdded(t, true); }
    catch (e) { toast(errText(e), 'err'); }
  };
}

function renderGuest(p) {
  $('#d-body').innerHTML = `<div class="card" style="margin-top:20px">
    ${p.bio ? `<p style="margin:0 0 14px;white-space:pre-wrap">${esc(p.bio)}</p>` : ''}
    <h3 style="margin-bottom:6px"><span>Статус «в сети» пока недоступен</span></h3>
    <p class="confirm-text">Telegram показывает время захода только вошедшим пользователям. Войдите — и Online Eye начнёт записывать каждый вход и выход ${esc(p.name)}. Человек ничего не узнает.</p>
    <button class="btn primary sm" id="g-login">Войти в Telegram</button></div>`;
  $('#g-login').onclick = guestLogin;
}

/* ----- day tab ----- */
function sessionRow(s, d0, d1, enter) {
  const startTxt = s.start < d0 ? `${dayLabel(dayKey(s.start), true)} ${fmtTS(s.start)}` : fmtTS(s.start);
  if (s.type === 's') {
    const live = s.end == null;
    const endTxt = live ? 'сейчас' : (s.est ? '≈' : '') + (s.end >= d1 ? `${dayLabel(dayKey(s.end), true)} ${fmtTS(s.end)}` : fmtTS(s.end));
    return `<div class="ev ${live ? 'live' : ''} ${enter}" ${s.est ? 'title="Приложение было закрыто — время выхода примерное"' : ''}>
      <span class="b"></span><span class="what">${live ? 'Сейчас в сети' : 'В сети'}</span>
      <span class="when mono">${startTxt} — ${endTxt}</span>
      <span class="dur mono" ${live ? `data-since="${s.start}"` : ''}>${fmtDur(sEnd(s) - s.start)}</span></div>`;
  }
  if (s.type === 'b') {
    return `<div class="ev blip ${enter}" title="Вход был, пока приложение не работало; известно только время выхода">
      <span class="b"></span><span class="what">Заходил(а)</span><span class="when mono">вышел(ла) в ${startTxt}</span><span class="dur">кратко</span></div>`;
  }
  return `<div class="ev hid ${enter}"><span class="b"></span><span class="what">Скрыл(а) статус</span>
    <span class="when mono">${startTxt}</span><span class="dur">${esc(HIDDEN_TG[s.h] || '')}</span></div>`;
}
function rowsWithGaps(sorted, d0, d1, enterFn) {
  const rows = [];
  sorted.forEach((s, i) => {
    rows.push(sessionRow(s, d0, d1, enterFn(s)));
    const prev = sorted[i + 1];
    if (prev && s.type !== 'h' && prev.type !== 'h') {
      const gap = s.start - sEnd(prev);
      if (gap > 1000) rows.push(`<div class="gap">не в сети ${fmtDur(gap, false)}</div>`);
    }
  });
  return rows.join('');
}

function renderDay(mode) {
  const p = personOf(S.selected);
  const body = $('#d-body');
  const events = S.logs.get(p.id) || [];
  const sessions = buildSessions(events);
  const allDays = daysOf(sessions);
  if (!S.day) S.day = allDays[0];
  const d0 = keyStart(S.day), d1 = nextDay(d0);
  const inDay = sessions.filter(s => s.start < d1 && sEnd(s) >= d0);
  const isToday = d0 === dayStart(Date.now());
  if (mode === 'full' || !S.keys) {
    mode = 'full';
    S.keys = new Set(inDay.map(s => s.type + s.start));
    body.innerHTML = `
      <div class="stats" id="d-stats"></div>
      <div class="day-bar"><div class="days" id="d-days"></div>
        <label class="date-pick" title="Открыть любую дату"><input type="date" id="d-date"></label></div>
      <div class="card"><h3><span id="d-tl-title"></span><span id="d-tl-total"></span></h3>
        <div class="tl" id="d-tl"></div>
        <div class="tl-hours"><span>00</span><span>03</span><span>06</span><span>09</span><span>12</span><span>15</span><span>18</span><span>21</span><span>24</span></div></div>
      <div class="card log"><h3><span>Журнал</span><span id="d-count"></span></h3><div id="d-log"></div></div>`;
    $('#d-days').onclick = e => {
      const c = e.target.closest('.day-chip');
      if (c) { S.day = c.dataset.k; renderDay('full'); }
    };
    const di = $('#d-date');
    di.max = dayKey(Date.now());
    di.min = allDays[allDays.length - 1];
    di.value = S.day;
    di.onchange = () => { if (di.value) { S.day = di.value; renderDay('full'); } };
  }

  // stats
  let total = 0, first = null, last = null, count = 0;
  for (const s of inDay) {
    if (s.type === 'h') continue;
    count++;
    total += Math.max(0, Math.min(sEnd(s), d1) - Math.max(s.start, d0));
    if (first == null || s.start < first) first = s.start;
    if (last == null || sEnd(s) > last) last = sEnd(s);
  }
  const live = inDay.find(s => s.end == null);
  const stats = [
    ['В сети за день', fmtDur(total, false), live ? `data-total="${total - (Date.now() - Math.max(live.start, d0))}" data-since="${Math.max(live.start, d0)}"` : ''],
    ['Заходов', String(count), ''],
    ['Первый вход', first != null ? (first < d0 ? '00:00' : fmtT(first)) : '—', ''],
    ['Последний раз', live && isToday ? 'сейчас' : last ? fmtT(last) : '—', '']
  ];
  $('#d-stats').innerHTML = stats.map(([k, v, attr], i) => `<div class="stat" style="--i:${i}${mode !== 'full' ? ';animation:none' : ''}"><div class="k">${k}</div><div class="v" ${attr}>${v}</div></div>`).join('');

  // chips: the 14 most recent days with data (+ the selected one)
  const chips = allDays.slice(0, 14);
  if (!chips.includes(S.day)) chips.push(S.day);
  chips.sort().reverse();
  $('#d-days').innerHTML = chips.map(k => `<button class="day-chip ${k === S.day ? 'sel' : ''}" data-k="${k}">${dayLabel(k, true)}</button>`).join('');

  // timeline
  $('#d-tl-title').textContent = `Активность · ${dayTitle(S.day)}`;
  $('#d-tl-total').textContent = total ? fmtDur(total, false) : '';
  const pct = ms => ((ms - d0) / (d1 - d0)) * 100;
  let tl = '';
  for (const s of inDay) {
    const fresh = mode === 'full' || !S.keys.has(s.type + s.start);
    const anim = fresh ? '' : 'animation:none;';
    if (s.type === 's') {
      const a = Math.max(s.start, d0), b = Math.min(sEnd(s), d1);
      const title = `${fmtT(s.start)} — ${s.end == null ? 'сейчас' : fmtT(s.end)} · ${fmtDur(sEnd(s) - s.start, false)}`;
      tl += `<div class="seg ${s.end == null ? 'live' : ''}" ${s.end == null ? `data-live-start="${a}"` : ''} style="${s.end == null ? '' : anim}left:${pct(a)}%;width:${Math.max(0, pct(b) - pct(a))}%" title="${title}"></div>`;
    } else if (s.type === 'b') {
      tl += `<div class="seg blip" style="${anim}left:${pct(s.start)}%" title="Заходил(а) · вышел(ла) в ${fmtT(s.start)}"></div>`;
    }
  }
  if (isToday) tl += `<div class="now" id="tl-now" style="left:${pct(Date.now())}%"></div>`;
  $('#d-tl').innerHTML = tl;

  // log
  const sorted = [...inDay].sort((a, b) => b.start - a.start);
  $('#d-count').textContent = count ? `${count} ${plural(count, 'заход', 'захода', 'заходов')}` : '';
  $('#d-log').innerHTML = sorted.length
    ? rowsWithGaps(sorted, d0, d1, s => (mode !== 'full' && !S.keys.has(s.type + s.start) ? 'enter' : ''))
    : `<div class="empty-day">${isToday ? (p.archived ? 'Записей за сегодня нет.' : 'Сегодня пока ни одного входа. Как только человек появится в сети — это будет записано.') : 'В этот день активности не было.'}</div>`;
  for (const s of inDay) S.keys.add(s.type + s.start);
}

/* ----- history tab ----- */
let histCache = null;
function renderHistory(mode) {
  const p = personOf(S.selected);
  const body = $('#d-body');
  if (mode === 'full' || !$('#h-stats')) {
    body.innerHTML = `
      <div class="range-bar">
        <div class="seg" id="h-range">${RANGES.map(([k, n]) => `<button data-r="${k}" class="${S.range.preset === k ? 'sel' : ''}">${n}</button>`).join('')}</div>
        <div class="custom-range" id="h-custom" ${S.range.preset === 'custom' ? '' : 'hidden'}><input type="date" id="h-from"> — <input type="date" id="h-to"></div>
        <span class="spacer"></span>
        <div class="seg" id="h-metric"><button data-m="entries" class="${S.metric === 'entries' ? 'sel' : ''}">Заходы</button><button data-m="time" class="${S.metric === 'time' ? 'sel' : ''}">Время в сети</button></div>
      </div>
      <div class="stats six" id="h-stats"></div>
      <div class="h-grid">
        <div class="card wide"><h3><span id="h-days-title"></span><span id="h-days-hint"></span></h3><div class="chart" id="h-days"></div></div>
        <div class="card"><h3><span id="h-hours-title"></span><span id="h-hours-top"></span></h3><div class="chart" id="h-hours"></div></div>
        <div class="card"><h3><span id="h-heat-title"></span></h3><div class="chart" id="h-heat"></div></div>
      </div>
      <div class="card log"><h3><span>Журнал за период</span><span id="h-count"></span></h3><div id="h-log"></div></div>`;
    const events = S.logs.get(p.id) || [];
    const today = dayKey(Date.now());
    const firstDay = events.length ? dayKey(events[0].t) : today;
    const from = $('#h-from'), to = $('#h-to');
    [from, to].forEach(i => { i.min = firstDay; i.max = today; });
    from.value = S.range.from || dayKey(addDays(Date.now(), -13));
    to.value = S.range.to || today;
    const applyCustom = () => { S.range = { preset: 'custom', from: from.value, to: to.value }; S.histDays = 20; renderHistory('data'); };
    from.onchange = applyCustom; to.onchange = applyCustom;
    $('#h-range').onclick = e => {
      const b = e.target.closest('button');
      if (!b) return;
      $$('#h-range button').forEach(x => x.classList.toggle('sel', x === b));
      $('#h-custom').hidden = b.dataset.r !== 'custom';
      if (b.dataset.r === 'custom') return applyCustom();
      S.range = { ...S.range, preset: b.dataset.r };
      S.histDays = 20;
      renderHistory('data');
    };
    $('#h-metric').onclick = e => {
      const b = e.target.closest('button');
      if (!b || b.dataset.m === S.metric) return;
      S.metric = b.dataset.m;
      $$('#h-metric button').forEach(x => x.classList.toggle('sel', x === b));
      drawCharts(true);
    };
    mode = 'data';
  }
  const events = S.logs.get(p.id) || [];
  const [a, b] = rangeBounds(events);
  const sessions = buildSessions(events);
  const st = rangeStats(sessions, a, b);
  histCache = { a, b, st, sessions };

  const days = Math.max(1, Math.round((Math.min(b, nextDay(dayStart(Date.now()))) - a) / DAY));
  const peakHour = st.hourN.indexOf(Math.max(...st.hourN));
  const cards = [
    ['Всего в сети', fmtDur(st.total, false)],
    ['Заходов', String(st.entries)],
    ['Средний сеанс', st.counted ? fmtDur(st.total / Math.max(1, st.counted), false) : '—'],
    ['В среднем за день', fmtDur(st.total / days, false)],
    ['Чаще всего', st.entries ? `${pad(peakHour)}:00–${pad((peakHour + 1) % 24)}:00` : '—'],
    ['Самый долгий', st.longest ? fmtDur(st.longest, false) : '—']
  ];
  $('#h-stats').innerHTML = cards.map(([k, v], i) => `<div class="stat" style="--i:${i}${mode === 'still' ? ';animation:none' : ''}"><div class="k">${k}</div><div class="v">${v}</div></div>`).join('');
  drawCharts(mode !== 'still');
  if (mode !== 'still') renderRangeLog();
}

function axisFmt(kind) {
  return kind === 'ms'
    ? v => { const m = Math.round(v / 60000); return m < 60 ? `${m}м` : `${+(m / 60).toFixed(1)}ч`; }
    : v => String(Math.round(v));
}
function ticks(max, kind) {
  const steps = kind === 'ms'
    ? [1, 2, 5, 10, 15, 30, 60, 120, 180, 240, 360, 480, 720, 1440, 2880, 5760, 14400, 28800].map(m => m * 60000)
    : [1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 5000, 10000];
  const step = steps.find(s => Math.ceil(max / s) <= 4) || steps[steps.length - 1];
  const count = Math.max(1, Math.ceil(max / step));
  return { step, count, top: step * count };
}
const roundTop = (x, y, w, h, r) => `M${x},${y + h}V${y + r}Q${x},${y} ${x + r},${y}H${x + w - r}Q${x + w},${y} ${x + w},${y + r}V${y + h}Z`;

function barChart(el, items, o) {
  const W = Math.max(200, Math.floor(el.clientWidth)), H = o.height || 190;
  const padL = 40, padR = 4, padT = 8, padB = 22;
  const n = items.length;
  const max = Math.max(0, ...items.map(i => i.v));
  if (!n || max <= 0) { el.innerHTML = `<div class="chart-empty">${o.empty || 'За этот период записей нет'}</div>`; return; }
  const tk = ticks(max, o.kind), fa = axisFmt(o.kind);
  const ih = H - padT - padB, iw = W - padL - padR;
  const slot = iw / n, gap = slot > 6 ? 2 : slot > 3 ? 1 : 0, bw = Math.max(1, Math.min(slot - gap, o.maxBar || 34));
  let g = '';
  for (let k = 1; k <= tk.count; k++) {
    const y = padT + ih - ((k * tk.step) / tk.top) * ih;
    g += `<line class="grid-line" x1="${padL}" x2="${W - padR}" y1="${y}" y2="${y}"/><text class="axis" x="${padL - 6}" y="${y + 3.5}" text-anchor="end">${fa(k * tk.step)}</text>`;
  }
  g += `<line class="base-line" x1="${padL}" x2="${W - padR}" y1="${padT + ih}" y2="${padT + ih}"/>`;
  let bars = '';
  items.forEach((it, i) => {
    if (it.v <= 0) return;
    const h = Math.max(2, (it.v / tk.top) * ih), x = padL + i * slot + (slot - bw) / 2, y = padT + ih - h;
    bars += `<path class="bar" data-i="${i}" style="animation-delay:${Math.min(i * 10, 450)}ms" d="${roundTop(x, y, bw, h, Math.min(4, bw / 2, h))}"/>`;
  });
  const every = Math.max(1, Math.ceil(n / Math.max(1, Math.floor(iw / (o.labelW || 46)))));
  let labels = '';
  items.forEach((it, i) => {
    if (i % every) return;
    labels += `<text class="axis" x="${padL + i * slot + slot / 2}" y="${H - 6}" text-anchor="middle">${esc(it.label)}</text>`;
  });
  let hits = '';
  items.forEach((_, i) => { hits += `<rect class="hit" data-i="${i}" x="${padL + i * slot}" y="${padT}" width="${slot}" height="${ih}"/>`; });
  el.classList.toggle('anim', !!o.anim);
  el.innerHTML = `<svg width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" role="img" aria-label="${esc(o.label || '')}">${g}<g class="bars">${bars}</g>${labels}${hits}</svg>`;
  bindHover(el, i => items[i].tip, o.onPick, '.bar');
}

function heatmap(el, m, o) {
  const W = Math.max(200, Math.floor(el.clientWidth));
  const padL = 26, padT = 2, padB = 18;
  const cw = (W - padL) / 24, ch = Math.min(24, Math.max(13, cw * 0.95));
  const H = padT + ch * 7 + padB;
  const max = Math.max(0, ...m.flat());
  if (max <= 0) { el.innerHTML = `<div class="chart-empty">${o.empty}</div>`; return; }
  let s = '';
  for (let r = 0; r < 7; r++) {
    s += `<text class="axis" x="${padL - 6}" y="${padT + r * ch + ch / 2 + 3.5}" text-anchor="end">${WD_MON[r]}</text>`;
    for (let c = 0; c < 24; c++) {
      const v = m[r][c];
      const x = padL + c * cw + 1, y = padT + r * ch + 1;
      const op = v > 0 ? (0.16 + 0.84 * Math.sqrt(v / max)).toFixed(3) : 1;
      s += `<rect class="${v > 0 ? 'cell' : 'cell0'}" data-i="${r * 24 + c}" x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${Math.max(1, cw - 2).toFixed(1)}" height="${(ch - 2).toFixed(1)}" rx="3" fill-opacity="${op}"/>`;
    }
  }
  for (let c = 0; c < 24; c += 3) s += `<text class="axis" x="${padL + c * cw + cw / 2}" y="${H - 4}" text-anchor="middle">${pad(c)}</text>`;
  el.classList.remove('anim');
  el.innerHTML = `<svg width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" role="img" aria-label="Активность по дням недели и часам">${s}</svg>`;
  bindHover(el, i => {
    const r = Math.floor(i / 24), c = i % 24;
    return `<b>${['Понедельник', 'Вторник', 'Среда', 'Четверг', 'Пятница', 'Суббота', 'Воскресенье'][r]}, ${pad(c)}:00–${pad((c + 1) % 24)}:00</b><br><span class="m">${o.fmt(m[r][c])}</span>`;
  }, null, 'rect');
}

function bindHover(el, tipOf, onPick, markSel) {
  const svg = $('svg', el);
  let shown = -1;
  const hl = i => {
    svg.classList.toggle('dim', i >= 0);
    $$(markSel, el).forEach(b => b.classList.toggle('hl', Number(b.dataset.i) === i));
  };
  el.onmousemove = e => {
    const h = e.target.closest('[data-i]');
    if (!h) { hideTip(); hl(-1); shown = -1; return; }
    const i = Number(h.dataset.i);
    hl(i); shown = i;
    showTip(tipOf(i), e.clientX, e.clientY);
  };
  el.onmouseleave = () => { hideTip(); hl(-1); shown = -1; };
  el.onclick = e => {
    const h = e.target.closest('[data-i]');
    if (!h) return;
    const i = Number(h.dataset.i);
    if (isTouch() && shown !== i) { shown = i; hl(i); showTip(tipOf(i), e.clientX, e.clientY); return; }
    hideTip();
    if (onPick) onPick(i);
  };
}

function drawCharts(anim) {
  if (!histCache || !$('#h-days')) return;
  const { a, b, st } = histCache;
  const time = S.metric === 'time';
  const fmtV = v => (time ? fmtDur(v, false) + ' в сети' : `${v} ${plural(v, 'заход', 'захода', 'заходов')}`);
  const kindV = time ? 'ms' : 'n';

  // per day / week / month
  const nDays = Math.round((b - a) / DAY);
  const unit = nDays > 730 ? 'month' : nDays > 120 ? 'week' : 'day';
  const items = [];
  for (let t = a; t < b;) {
    const next = Math.min(b, unit === 'day' ? nextDay(t) : unit === 'week' ? addDays(t, 7) : nextMonth(t));
    let ms = 0, n = 0;
    for (let d = t; d < next; d = nextDay(d)) { const e = st.byDay.get(dayKey(d)); if (e) { ms += e.ms; n += e.n; } }
    const d = new Date(t);
    const label = unit === 'month' ? `${MONTHS_S[d.getMonth()]} ${String(d.getFullYear()).slice(2)}` : `${pad(d.getDate())}.${pad(d.getMonth() + 1)}`;
    const head = unit === 'day' ? dayTitle(dayKey(t)) : unit === 'week' ? `${fmtDate(t)} — ${fmtDate(next - 1)}` : `${MONTHS_N[d.getMonth()]} ${d.getFullYear()}`;
    const v = time ? ms : n;
    items.push({ v, t, next, label, tip: `<b>${head}</b><br>${fmtDur(ms, false)} в сети<br><span class="m">${n} ${plural(n, 'заход', 'захода', 'заходов')}</span>` });
    t = next;
  }
  $('#h-days-title').textContent = `${time ? 'Время в сети' : 'Заходы'} по ${unit === 'day' ? 'дням' : unit === 'week' ? 'неделям' : 'месяцам'}`;
  $('#h-days-hint').textContent = unit === 'day' ? 'нажмите на столбик — откроется день' : 'нажмите — приблизить период';
  barChart($('#h-days'), items, {
    kind: kindV, anim, height: 200, label: 'По дням',
    labelW: unit === 'month' ? 52 : 46,
    onPick: i => {
      const it = items[i];
      if (unit === 'day') {
        S.tab = 'day'; S.day = dayKey(it.t); S.keys = null;
        $$('#d-tabs button').forEach(x => x.classList.toggle('sel', x.dataset.tab === 'day'));
        renderDay('full');
      } else {
        S.range = { preset: 'custom', from: dayKey(it.t), to: dayKey(it.next - 1) };
        S.histDays = 20;
        renderHistory('full');
      }
    }
  });

  // by hour
  const hours = (time ? st.hourMs : st.hourN).map((v, h) => ({
    v, label: pad(h),
    tip: `<b>${pad(h)}:00–${pad((h + 1) % 24)}:00</b><br>${st.hourN[h]} ${plural(st.hourN[h], 'заход', 'захода', 'заходов')}<br><span class="m">${fmtDur(st.hourMs[h], false)} в сети</span>`
  }));
  $('#h-hours-title').textContent = time ? 'Время в сети по часам' : 'Когда заходит · по часам';
  barChart($('#h-hours'), hours, { kind: kindV, anim, height: 170, labelW: 30, label: 'По часам' });

  // weekday × hour
  $('#h-heat-title').textContent = `${time ? 'Время в сети' : 'Заходы'}: дни недели × часы`;
  heatmap($('#h-heat'), time ? st.heatMs : st.heatN, { fmt: fmtV, empty: 'За этот период записей нет' });
}

function renderRangeLog() {
  const { a, b, sessions } = histCache;
  const inRange = sessions.filter(s => s.start < b && sEnd(s) >= a).sort((x, y) => y.start - x.start);
  const groups = new Map();
  for (const s of inRange) {
    const k = dayKey(Math.max(s.start, a));
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k).push(s);
  }
  const keys = [...groups.keys()];
  const entries = inRange.filter(s => s.type !== 'h').length;
  $('#h-count').textContent = entries ? `${entries} ${plural(entries, 'заход', 'захода', 'заходов')} · ${keys.length} ${plural(keys.length, 'день', 'дня', 'дней')}` : '';
  if (!keys.length) { $('#h-log').innerHTML = '<div class="empty-day">За этот период записей нет.</div>'; return; }
  const html = keys.slice(0, S.histDays).map((k, gi) => {
    const list = groups.get(k);
    const d0 = keyStart(k), d1 = nextDay(d0);
    const ms = list.reduce((acc, s) => acc + (s.type === 'h' ? 0 : Math.max(0, Math.min(sEnd(s), d1) - Math.max(s.start, d0))), 0);
    const n = list.filter(s => s.type !== 'h').length;
    return `<details class="day-group" ${gi < 2 ? 'open' : ''}><summary>${ic('i-chev')}${esc(dayTitle(k))}<span>${fmtDur(ms, false)} · ${n} ${plural(n, 'заход', 'захода', 'заходов')}</span></summary>
      <div class="rows">${rowsWithGaps(list, d0, d1, () => '')}</div></details>`;
  }).join('');
  $('#h-log').innerHTML = html + (keys.length > S.histDays ? `<button class="btn ghost sm more-btn" id="h-more">Показать ещё (${keys.length - S.histDays})</button>` : '');
  const more = $('#h-more');
  if (more) more.onclick = () => { S.histDays += 30; renderRangeLog(); };
}

/* ---------- archive ---------- */
async function openArchive() {
  if (S.guest) return;
  S.view = 'archive';
  S.selected = null;
  markSidebar();
  slideIn();
  const el = $('#detail');
  el.innerHTML = `<div class="d-wrap"><div class="res-spin"><span class="spin"></span></div></div>`;
  let list = [];
  try { list = await invoke('list_logs'); } catch (e) { toast(errText(e), 'err'); }
  if (S.view !== 'archive') return;
  S.archive = new Map(list.map(x => [x.id, x]));
  const desk = S.platform !== 'android';
  const line2 = x => {
    const st = x.status;
    if (st?.kind === 'online') return '<span class="on">в сети сейчас</span>';
    if (st?.kind === 'offline') return `был(а) ${esc(fmtAgo(st.last_seen))}`;
    const reg = x.reg ? `зафикс. <b>${esc(fmtAgo(x.reg))}</b>` : 'входов не зафиксировано';
    if (st?.kind === 'hidden') return `<s>${HIDDEN_TG[st.hidden] || 'скрыто'}</s> · ${reg}`;
    return reg;
  };
  el.innerHTML = `<div class="d-wrap">
    <div class="a-head"><button class="icon-btn back-btn" id="a-back">${ic('i-back')}</button>
      <div><h2>Журналы</h2><div class="muted">${list.length} ${plural(list.length, 'человек', 'человека', 'человек')} · записи хранятся бессрочно, графики — внутри каждого журнала</div></div>
      ${desk ? `<button class="btn ghost sm" id="a-folder">${ic('i-folder')} Папка</button>` : ''}</div>
    ${list.length ? `<div class="a-list">${list.map((x, i) => `<button class="a-row ${x.status?.kind === 'online' ? 'online' : ''}" data-id="${x.id}" style="--i:${Math.min(i, 20)}">
        ${avaHtml(x)}<div class="meta">
          <div class="nm">${esc(x.name)}<span class="badge ${x.tracked ? 'live' : ''}">${x.tracked ? 'наблюдение' : 'архив'}</span></div>
          <div class="ln">${line2(x)}</div>
          <div class="ln">${x.first ? 'с ' + fmtDate(x.first) + ' · ' : ''}${x.sessions} ${plural(x.sessions, 'заход', 'захода', 'заходов')} · ${fmtDur(x.total_ms, false)}</div>
        </div>${ic('i-chev')}</button>`).join('')}</div>`
      : `<div class="welcome" style="height:auto;padding:60px 0"><div><svg class="big"><use href="#mask"/></svg><h2>Журналов пока нет</h2><div>Добавьте человека — и здесь появится его журнал.</div></div></div>`}
  </div>`;
  $('#a-back').onclick = slideOut;
  const f = $('#a-folder');
  if (f) f.onclick = () => invoke('open_data_dir').catch(e => toast(errText(e), 'err'));
  el.querySelector('.a-list')?.addEventListener('click', e => {
    const r = e.target.closest('.a-row');
    if (r) select(Number(r.dataset.id), 'history');
  });
}

/* ---------- live events ---------- */
function onStatus({ id, status, reg }) {
  const t = S.targets.get(id);
  if (!t) return;
  const was = kind(t);
  t.status = status;
  if (reg !== undefined && reg !== null) t.reg = reg;
  updateItem(t, was !== 'online' && status.kind === 'online');
  if (S.view === 'person' && S.selected === id) updateHead(t);
}
let histTimer = null;
function onLog({ id, event }) {
  const t = S.targets.get(id);
  if (t && event.k !== 'hidden') t.reg = event.t;
  const arr = S.logs.get(id);
  if (!arr) return;
  arr.push(event);
  if (S.view !== 'person' || S.selected !== id || !$('#d-body')) return;
  if (S.tab === 'history') {
    clearTimeout(histTimer);
    histTimer = setTimeout(() => { if (S.tab === 'history' && S.selected === id) renderHistory('still'); }, 800);
  } else renderDay('update');
}

let ticks_ = 0;
let lastDay = dayKey(Date.now());
function tick() {
  ticks_++;
  const now = Date.now();
  if (floodUntil) renderNet();
  $$('#d-log [data-since]').forEach(e => (e.textContent = fmtDur(now - Number(e.dataset.since))));
  const tot = $('#d-stats [data-total]');
  if (tot) tot.textContent = fmtDur(Number(tot.dataset.total) + now - Number(tot.dataset.since), false);
  if (ticks_ % 5 === 0 && S.view === 'person') {
    const p = personOf(S.selected);
    if (p) updateHead(p);
  }
  if (ticks_ % 20 === 0) {
    S.targets.forEach(t => updateItem(t, false));
    const d0 = S.day ? keyStart(S.day) : 0;
    const pct = ms => ((ms - d0) / DAY) * 100;
    const nowEl = $('#tl-now');
    if (nowEl) nowEl.style.left = pct(now) + '%';
    $$('#d-tl .seg.live').forEach(s => (s.style.width = Math.max(0, pct(now) - pct(Number(s.dataset.liveStart))) + '%'));
  }
  const today = dayKey(now);
  if (today !== lastDay) {
    if (S.day === lastDay && $('#d-log')) { S.day = today; renderDay('full'); }
    lastDay = today;
  }
}

/* ---------- add ---------- */
function onAdded(t, open) {
  if (S.targets.has(t.id)) { toast(`${t.name} уже в списке`); return; }
  S.targets.set(t.id, t);
  S.order.push(t.id);
  S.archive.delete(t.id);
  renderList(false, t.id);
  toast(`${t.name} — наблюдение включено`, 'ok');
  if (open || (!S.selected && !isNarrow())) { S.logs.delete(t.id); select(t.id); }
}

function openAdd() {
  if (S.msgr === 'discord') return openAddDiscord();
  const guest = S.guest;
  const m = modal(`<div class="m-head"><h3>Найти человека</h3><button class="icon-btn" data-close>${ic('i-x')}</button></div>
    <div class="m-body">
      <div class="sec">${guest ? 'Юзернейм или ссылка' : 'Юзернейм, ссылка, номер или имя'}</div>
      <form class="add-row" id="add-f"><input class="input" id="add-q" placeholder="${guest ? '@username или t.me/…' : '@username, t.me/…, +7999… или имя'}" autocomplete="off" spellcheck="false">
        <button class="btn primary" title="Добавить">${ic('i-plus')}</button></form>
      <div class="search-hint">${ic('i-search')}${guest ? 'В гостевом режиме видно имя и фото профиля. Статус появится после входа.' : 'Можно найти любого — даже если его нет в контактах. Человек не получит никаких уведомлений.'}</div>
      ${guest ? '' : `<div id="found-wrap" hidden><div class="sec">Найдено в Telegram</div><div class="contacts" id="found"></div></div>
      <div class="sec">Контакты</div>
      <div class="contacts" id="contacts"><div class="empty-day">Загрузка контактов…</div></div>`}
    </div>`);
  const q = $('#add-q', m.el);
  setTimeout(() => q.focus(), 50);
  let contacts = null;
  const itemsHtml = list => list.map(c => `<button class="c-item ${S.targets.has(c.id) ? 'added' : ''} ${c.status?.kind === 'online' ? 'online' : ''}" data-id="${c.id}">
      ${avaHtml(c)}<div class="t-meta"><div class="t-name">${esc(c.name)}</div><div class="t-sub">${c.username ? '@' + esc(c.username) + ' · ' : ''}${subHtml(c, false)}</div></div>
      <span class="plus">${ic(S.targets.has(c.id) ? 'i-check' : 'i-plus')}</span></button>`).join('');
  const draw = () => {
    if (!contacts) return;
    const box = $('#contacts', m.el);
    const f = q.value.trim().toLowerCase().replace(/^@/, '');
    const list = contacts.filter(c => !f || c.name.toLowerCase().includes(f) || (c.username || '').toLowerCase().includes(f)).slice(0, 300);
    box.innerHTML = list.length ? itemsHtml(list) : `<div class="empty-day">${contacts.length ? 'В контактах не нашлось' : 'Контактов нет — ищите по юзернейму выше'}</div>`;
  };
  let searchT = null, searchSeq = 0;
  const global = () => {
    if (guest) return;
    clearTimeout(searchT);
    const v = q.value.trim().replace(/^@/, '');
    const wrap = $('#found-wrap', m.el), box = $('#found', m.el);
    if (v.length < 3 || /^\+?\d[\d\s()-]*$/.test(v)) { wrap.hidden = true; return; }
    searchT = setTimeout(async () => {
      const seq = ++searchSeq;
      wrap.hidden = false;
      box.innerHTML = '<div class="res-spin"><span class="spin"></span></div>';
      try {
        const res = await invoke('search_global', { query: v });
        if (seq !== searchSeq || !m.el.isConnected) return;
        box.innerHTML = res.length ? itemsHtml(res) : '<div class="empty-day">Ничего не нашлось — проверьте юзернейм</div>';
      } catch (err) { if (seq === searchSeq) box.innerHTML = `<div class="empty-day">${esc(errText(err))}</div>`; }
    }, 450);
  };
  q.addEventListener('input', () => { draw(); global(); });
  m.el.addEventListener('click', async e => {
    const it = e.target.closest('.c-item');
    if (!it || it.classList.contains('added')) return;
    it.classList.add('added');
    try { onAdded(await invoke('add_contact', { id: Number(it.dataset.id) })); draw(); }
    catch (err) { it.classList.remove('added'); toast(errText(err), 'err'); }
  });
  $('#add-f', m.el).onsubmit = e => {
    e.preventDefault();
    const v = q.value.trim();
    if (!v) { shake(q); return; }
    busy($('#add-f button', m.el), async () => {
      try { onAdded(await invoke('add_target', { query: v })); q.value = ''; draw(); if (!guest) $('#found-wrap', m.el).hidden = true; }
      catch (err) { shake(q); toast(errText(err), 'err'); }
    });
  };
  if (!guest) {
    invoke('get_contacts').then(c => { contacts = c; draw(); }).catch(err => { contacts = []; draw(); toast(errText(err), 'err'); });
  }
}

/* ---------- sounds ---------- */
const soundCache = new Map();
let previewCtx = null, previewSrc = null;
const soundKey = (name, target) => (name === 'own' ? `own:${target}` : name);
async function soundUrl(name, target) {
  const key = soundKey(name, target);
  if (!soundCache.has(key)) soundCache.set(key, await invoke('get_sound', { name, target: target ?? null }));
  return soundCache.get(key);
}
async function playSound(name, volume = 100, target = null) {
  if (!name || name === 'none' || volume <= 0) return;
  try {
    const url = await soundUrl(name, target);
    if (!url) return;
    const bin = atob(url.split(',')[1]);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    previewCtx = previewCtx || new (window.AudioContext || window.webkitAudioContext)();
    if (previewCtx.state === 'suspended') await previewCtx.resume();
    const buf = await previewCtx.decodeAudioData(bytes.buffer);
    if (previewSrc) { try { previewSrc.stop(); } catch { /* already stopped */ } }
    const src = previewCtx.createBufferSource();
    src.buffer = buf;
    const g = volume / 100;
    if (g > 1) {
      const shaper = previewCtx.createWaveShaper();
      const curve = new Float32Array(2048);
      for (let i = 0; i < curve.length; i++) curve[i] = Math.tanh(g * (i / (curve.length - 1) * 2 - 1));
      shaper.curve = curve;
      src.connect(shaper).connect(previewCtx.destination);
    } else {
      const gain = previewCtx.createGain();
      gain.gain.value = g;
      src.connect(gain).connect(previewCtx.destination);
    }
    src.start();
    previewSrc = src;
  } catch (e) { toast('Не удалось проиграть звук', 'err'); }
}

const soundName = k => SOUNDS.find(x => x[0] === k)?.[1] || (k === 'own' ? 'Особый звук' : k);
function refreshBell(p) {
  const b = $('#d-bell');
  if (!b) return;
  const custom = p.notify !== false && (p.sound != null || p.volume != null);
  b.innerHTML = ic(p.notify === false ? 'i-bell-off' : 'i-bell');
  b.classList.toggle('accent', custom);
  b.title = p.notify === false ? 'Уведомления выключены' : custom ? 'Свой звук/громкость — настроить' : 'Уведомления — настроить';
}

/** Per-person alert settings: on/off, own sound, own volume. */
async function openAlerts(p) {
  const gv = S.settings.volume ?? 100;
  const common = soundName(S.settings.sound || 'drop');
  const st = { notify: p.notify !== false, sound: p.sound ?? null, volume: p.volume ?? null };
  const first = esc(String(p.name).split(/\s+/)[0]);
  const m = modal(`<div class="m-head"><h3>Уведомления · ${esc(p.name)}</h3><button class="icon-btn" data-close>${ic('i-x')}</button></div>
    <div class="m-body">
      <div class="toggle-row"><div>Сообщать, когда ${first} в сети<small>Настройки ниже действуют только для этого человека</small></div><button class="switch ${st.notify ? 'on' : ''}" id="a-on"></button></div>
      <div id="a-rest">
        <div class="sec">Звук</div>
        <div class="sound-list" id="a-sounds"></div>
        <div class="row-btns"><button class="btn ghost" id="a-upload">${ic('i-upload')} Загрузить особый звук (до 10 с)</button></div>
        <input type="file" id="a-file" accept="audio/*,.mp3,.wav,.ogg,.m4a,.aac,.flac" hidden>
        <div class="sec">Громкость</div>
        <div class="seg" id="a-volmode"><button data-m="common">Как у всех · ${gv}%</button><button data-m="own">Своя</button></div>
        <div class="vol-row" id="a-volrow"><span class="ic-wrap">${ic('i-bell')}</span><input type="range" class="range" id="a-vol" min="0" max="150" step="5"><b class="mono" id="a-vol-v"></b></div>
        <div class="row-btns"><button class="btn ghost" id="a-test">${ic('i-bell')} Проверить уведомление</button></div>
      </div>
    </div>`);
  let hasOwn = st.sound === 'own';
  if (!hasOwn) { try { hasOwn = !!(await soundUrl('own', p.id)); } catch { hasOwn = false; } }
  const effVol = () => (st.volume ?? gv);
  const persist = async () => {
    try {
      await invoke('set_target_alert', { id: p.id, notify: st.notify, sound: st.sound, volume: st.volume });
      p.notify = st.notify; p.sound = st.sound; p.volume = st.volume;
      refreshBell(p);
    } catch (e) { toast(errText(e), 'err'); }
  };
  const draw = () => {
    $('#a-rest', m.el).style.cssText = st.notify ? '' : 'opacity:.45;pointer-events:none';
    const rows = [[null, `Как у всех · ${common}`], ...SOUNDS.filter(([k]) => k !== 'custom' || S.customSound)];
    if (hasOwn) rows.push(['own', `Особый звук · ${first}`]);
    $('#a-sounds', m.el).innerHTML = rows.map(([k, n]) => `<div class="sound-row ${st.sound === k ? 'sel' : ''}" data-s="${k ?? ''}">
      <span class="radio"></span><span class="nm">${n}</span>
      ${k === 'none' ? '' : `<button class="icon-btn" data-play="${k ?? ''}" title="Прослушать">${ic('i-play')}</button>`}</div>`).join('');
    const own = st.volume != null;
    $$('#a-volmode button', m.el).forEach(b => b.classList.toggle('sel', (b.dataset.m === 'own') === own));
    $('#a-volrow', m.el).style.display = own ? '' : 'none';
    $('#a-vol', m.el).value = effVol();
    $('#a-vol-v', m.el).textContent = effVol() + '%';
  };
  draw();
  const playCur = k => playSound(k ?? (S.settings.sound || 'drop'), effVol(), p.id);
  $('#a-on', m.el).onclick = () => { st.notify = !st.notify; $('#a-on', m.el).classList.toggle('on', st.notify); draw(); persist(); };
  $('#a-sounds', m.el).onclick = e => {
    const pl = e.target.closest('[data-play]');
    if (pl) { playCur(pl.dataset.play || null); return; }
    const row = e.target.closest('.sound-row');
    if (!row) return;
    st.sound = row.dataset.s || null;
    draw(); persist(); playCur(st.sound);
  };
  $('#a-volmode', m.el).onclick = e => {
    const b = e.target.closest('button');
    if (!b) return;
    st.volume = b.dataset.m === 'own' ? (st.volume ?? gv) : null;
    draw(); persist();
  };
  const vol = $('#a-vol', m.el);
  vol.oninput = () => { $('#a-vol-v', m.el).textContent = vol.value + '%'; };
  vol.onchange = () => { st.volume = Number(vol.value); persist(); playCur(st.sound); };
  const file = $('#a-file', m.el);
  $('#a-upload', m.el).onclick = () => file.click();
  file.onchange = () => {
    const f = file.files[0]; file.value = '';
    if (f) openTrimmer(f, () => { hasOwn = true; st.sound = 'own'; st.notify = true; $('#a-on', m.el).classList.add('on'); draw(); refreshBell(p); }, p);
  };
  $('#a-test', m.el).onclick = () => invoke('test_notification', { target: p.id }).catch(e => toast(errText(e), 'err'));
}

function encodeWav(samples, rate) {
  const buf = new ArrayBuffer(44 + samples.length * 2);
  const v = new DataView(buf);
  const w = (o, s) => { for (let i = 0; i < s.length; i++) v.setUint8(o + i, s.charCodeAt(i)); };
  w(0, 'RIFF'); v.setUint32(4, 36 + samples.length * 2, true); w(8, 'WAVEfmt ');
  v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true);
  v.setUint32(24, rate, true); v.setUint32(28, rate * 2, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true);
  w(36, 'data'); v.setUint32(40, samples.length * 2, true);
  for (let i = 0; i < samples.length; i++) v.setInt16(44 + i * 2, Math.max(-1, Math.min(1, samples[i])) * 32767, true);
  return new Uint8Array(buf);
}
function toBase64(bytes) {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

async function openTrimmer(file, onDone, target = null) {
  let buf;
  try {
    const ctx = new (window.AudioContext || window.webkitAudioContext)();
    buf = await ctx.decodeAudioData(await file.arrayBuffer());
    ctx.close();
  } catch { toast('Не удалось прочитать файл — подойдут mp3, wav, ogg, m4a', 'err'); return; }
  const dur = buf.duration;
  if (dur < 0.2) { toast('Звук слишком короткий', 'err'); return; }
  const MAX = 10, MIN = 0.3;
  let start = 0, len = Math.min(MAX, dur);
  const m = modal(`<div class="m-head"><h3>${target ? 'Особый звук · ' + esc(target.name) : 'Свой звук уведомления'}</h3><button class="icon-btn" data-close>${ic('i-x')}</button></div>
    <div class="m-body">
      <div class="sec">${esc(file.name)}</div>
      <div class="trim" id="trim"><canvas></canvas><div class="sel" id="tsel"><div class="h l"></div><div class="h r"></div></div><div class="playhead" id="tph"></div></div>
      <div class="trim-info"><span>Фрагмент: <b id="t-range"></b></span><span>Длина: <b id="t-len"></b> из ${fmtSec(dur)}</span></div>
      <p class="note-small" style="margin:-6px 0 14px">${dur > MAX ? 'Звук длиннее 10 секунд — перетащите рамку на нужный кусок или сузьте её за края. Прослушайте и нажмите «Готово».' : 'Можно обрезать звук, потянув рамку за края.'}</p>
      <div class="btn-row"><button class="btn ghost" id="t-play">${ic('i-play')} Прослушать</button><button class="btn ghost" data-close>Отмена</button><button class="btn primary" id="t-ok">Готово</button></div>
    </div>`);
  const trim = $('#trim', m.el), sel = $('#tsel', m.el), ph = $('#tph', m.el), canvas = $('canvas', trim);
  // waveform
  const drawWave = () => {
    const dpr = devicePixelRatio || 1, W = trim.clientWidth, H = trim.clientHeight;
    canvas.width = W * dpr; canvas.height = H * dpr;
    const c = canvas.getContext('2d');
    c.scale(dpr, dpr);
    const data = buf.getChannelData(0), step = Math.max(1, Math.floor(data.length / W));
    c.fillStyle = getComputedStyle(document.documentElement).getPropertyValue('--muted').trim() || '#888';
    for (let x = 0; x < W; x++) {
      let mn = 1, mx = -1;
      for (let i = x * step, e = Math.min(data.length, i + step); i < e; i += 4) { const v = data[i]; if (v < mn) mn = v; if (v > mx) mx = v; }
      const y1 = (1 - mx) * H / 2, y2 = (1 - mn) * H / 2;
      c.globalAlpha = 0.55;
      c.fillRect(x, y1, 1, Math.max(1, y2 - y1));
    }
  };
  const layout = () => {
    sel.style.left = (start / dur) * 100 + '%';
    sel.style.width = (len / dur) * 100 + '%';
    $('#t-range', m.el).textContent = `${fmtSec(start)} — ${fmtSec(start + len)}`;
    $('#t-len', m.el).textContent = `${len.toFixed(1)} с`;
  };
  requestAnimationFrame(() => { drawWave(); layout(); });
  // dragging
  let drag = null;
  sel.addEventListener('pointerdown', e => {
    e.preventDefault();
    sel.setPointerCapture(e.pointerId);
    const h = e.target.closest('.h');
    drag = { mode: h ? (h.classList.contains('l') ? 'l' : 'r') : 'move', x: e.clientX, start, len };
    stop();
  });
  sel.addEventListener('pointermove', e => {
    if (!drag) return;
    const dt = ((e.clientX - drag.x) / trim.clientWidth) * dur;
    if (drag.mode === 'move') start = Math.min(Math.max(0, drag.start + dt), dur - len);
    else if (drag.mode === 'r') len = Math.min(Math.max(MIN, drag.len + dt), MAX, dur - start);
    else {
      const end = drag.start + drag.len;
      start = Math.min(Math.max(0, drag.start + dt, end - MAX), end - MIN);
      len = end - start;
    }
    layout();
  });
  const endDrag = () => { drag = null; };
  sel.addEventListener('pointerup', endDrag);
  sel.addEventListener('pointercancel', endDrag);
  // preview
  let actx = null, src = null, raf = 0;
  const playBtn = $('#t-play', m.el);
  function stop() {
    if (src) { try { src.stop(); } catch { /* already stopped */ } src = null; }
    cancelAnimationFrame(raf);
    ph.style.display = 'none';
    playBtn.innerHTML = `${ic('i-play')} Прослушать`;
  }
  playBtn.onclick = () => {
    if (src) return stop();
    actx = actx || new (window.AudioContext || window.webkitAudioContext)();
    src = actx.createBufferSource();
    src.buffer = buf;
    src.connect(actx.destination);
    const t0 = actx.currentTime;
    src.start(0, start, len);
    src.onended = stop;
    playBtn.innerHTML = `${ic('i-stop')} Стоп`;
    ph.style.display = 'block';
    const loop = () => {
      const p = Math.min(1, (actx.currentTime - t0) / len);
      ph.style.left = ((start + p * len) / dur) * 100 + '%';
      if (src) raf = requestAnimationFrame(loop);
    };
    loop();
  };
  m.onClose(() => { stop(); if (actx) actx.close(); });
  $('#t-ok', m.el).onclick = () => busy($('#t-ok', m.el), async () => {
    try {
      const rate = 22050;
      const off = new OfflineAudioContext(1, Math.ceil(len * rate), rate);
      const s = off.createBufferSource();
      s.buffer = buf;
      const g = off.createGain();
      g.gain.setValueAtTime(0, 0);
      g.gain.linearRampToValueAtTime(1, 0.01);
      g.gain.setValueAtTime(1, Math.max(0.02, len - 0.05));
      g.gain.linearRampToValueAtTime(0, len);
      s.connect(g).connect(off.destination);
      s.start(0, start, len);
      const out = await off.startRendering();
      const wav = encodeWav(out.getChannelData(0), rate);
      if (target) {
        await invoke('save_sound', { data: toBase64(wav), target: target.id });
        soundCache.delete(soundKey('own', target.id));
        target.sound = 'own';
        target.notify = true;
        m.close();
        toast(`Особый звук сохранён · ${target.name}`, 'ok');
      } else {
        await invoke('save_sound', { data: toBase64(wav), target: null });
        await invoke('set_setting', { key: 'sound', value: 'custom' });
        soundCache.delete('custom');
        S.customSound = true;
        S.settings.sound = 'custom';
        m.close();
        toast('Свой звук сохранён и выбран', 'ok');
      }
      if (onDone) onDone();
    } catch (e) { toast(errText(e), 'err'); }
  });
}

/* ---------- settings ---------- */
function openSettings() {
  const desk = S.platform !== 'android';
  const guest = S.guest;
  const sw = (k, title, sub) => `<div class="toggle-row"><div>${title}<small>${sub}</small></div><button class="switch ${S.settings[k] ? 'on' : ''}" data-k="${k}"></button></div>`;
  const segRow = (k, title, sub, opts) => `<div class="seg-row"><div>${title}<small>${sub}</small></div>
    <div class="seg" data-k="${k}">${opts.map(([v, n]) => `<button data-v="${v}" class="${Number(S.settings[k]) === v ? 'sel' : ''}">${n}</button>`).join('')}</div></div>`;
  const me = S.me || {};
  const m = modal(`<div class="m-head"><h3>Настройки</h3><button class="icon-btn" data-close>${ic('i-x')}</button></div>
    <div class="m-body">
      <div class="sec">Тема</div>
      <div class="themes">${THEMES.map(([k, n, bg, ac]) => `<button class="theme-opt ${document.documentElement.dataset.theme === k ? 'sel' : ''}" data-t="${k}">
        <div class="sw" style="background:${bg};border:1px solid rgba(128,128,128,.25)"><i style="background:${ac};box-shadow:0 0 10px ${ac}"></i></div>${n}</button>`).join('')}</div>
      ${guest ? '' : `<div class="sec">Обновление статуса</div>
        ${segRow('fg_ms', 'Когда приложение открыто', 'Как часто спрашивать Telegram', FG_OPTS)}
        ${segRow('bg_ms', desk ? 'В фоне и в трее' : 'В фоне', 'Экономит трафик и батарею', BG_OPTS)}
        <p class="note-small">Входы контактов Telegram присылает сам и мгновенно — опрос нужен для остальных. Если Telegram попросит паузу, приложение само сбавит темп.</p>
      <div class="sec">Уведомления</div>
        ${sw('notify', 'Сообщать о входе в сеть', 'Свой звук и громкость для человека — колокольчик в его карточке')}
        <div class="vol-row"><div>Громкость<small>Для всех, у кого не задана своя</small></div>
          <input type="range" class="range" id="s-vol" min="0" max="150" step="5" value="${S.settings.volume ?? 100}"><b class="mono" id="s-vol-v">${S.settings.volume ?? 100}%</b></div>
        <div class="sound-list" id="s-sounds"></div>
        <div class="row-btns">
          <button class="btn ghost" id="s-upload">${ic('i-upload')} Свой звук (до 10 с)</button>
          <button class="btn ghost" id="s-test">${ic('i-bell')} Проверить</button>
        </div>
        <input type="file" id="s-file" accept="audio/*,.mp3,.wav,.ogg,.m4a,.aac,.flac" hidden>`}
      ${`<div class="sec">Discord</div>
        <div class="toggle-row"><div>Бот Discord<small id="s-dc-st">${esc(S.discState?.has_token ? (S.discState.state === 'ok' ? `подключён · ${S.discState.me || 'бот'} · серверов: ${S.discState.guilds || 0}` : DC_STATES[S.discState.state] || '') : 'не подключён — нужен свой бот')}</small></div>
          <button class="btn ghost sm" id="s-dc">${ic('i-key')} Настроить</button></div>
        <button class="link-btn" id="s-dc-guide">${ic('i-book')} Как создать бота — инструкция с картинками</button>`}
      ${guest ? '' : `<div class="sec">Связь устройств · запись 24/7</div>
        <p class="note-small" style="margin:0 0 8px">Свяжите телефон и компьютер: устройство, которое всегда включено, работает как сервер, а остальные забирают с него журнал и список людей — даже за время, когда были выключены. Бесплатно, через Tailscale.</p>
        <details class="howto"><summary>${ic('i-chev')} Как связать через Tailscale — 2 минуты</summary>
          <ol>
            <li>Установите <b>Tailscale</b> на компьютер и на телефон — <a class="link" data-open="https://tailscale.com/download">tailscale.com/download</a> — и войдите в обоих одним аккаунтом (Google, Microsoft или Apple). Это бесплатно.</li>
            <li>На устройстве, которое всегда включено, поставьте галочку <b>«Работать как сервер»</b>.</li>
            <li>Нажмите <b>«Отправить в Избранное»</b> — код подключения придёт вам в Telegram.</li>
            <li>На другом устройстве откройте Избранное в Telegram, скопируйте код, вставьте его ниже в «Подключиться» и нажмите <b>«Подключить»</b>.</li>
          </ol>
        </details>
        <div class="toggle-row"><div>Работать как сервер<small>Другие ваши устройства будут получать отсюда журнал и список людей</small></div><button class="switch ${S.settings.host_on ? 'on' : ''}" id="host-on"></button></div>
        <div id="host-box" class="host-box" ${S.settings.host_on ? '' : 'hidden'}></div>
        <div class="sub-sec">Подключиться к другому устройству или серверу</div>
        <label class="field"><span>Код подключения</span><input class="input mono" id="srv-code" placeholder="вставьте код: http://100.x.x.x:8787#xxxx-xxxx-xxxx" autocomplete="off" spellcheck="false"></label>
        <label class="field"><span>Адрес</span><input class="input" id="srv-url" placeholder="http://100.x.x.x:8787" autocomplete="off" spellcheck="false" value="${esc(S.settings.server_url || '')}"></label>
        <label class="field"><span>Токен</span><input class="input mono" id="srv-token" placeholder="xxxx-xxxx-xxxx" autocomplete="off" spellcheck="false" value="${esc(S.settings.server_token || '')}"></label>
        <div class="row-btns" style="margin-top:0">
          <button class="btn ghost" id="srv-check">Проверить</button>
          <button class="btn ${S.settings.server_on ? 'danger' : 'primary'}" id="srv-toggle">${S.settings.server_on ? 'Отключить' : 'Подключить'}</button>
        </div>
        <div class="note-small" id="srv-status"></div>`}
      ${desk ? `<div class="sec">Система</div>
        ${sw('autostart', 'Автозапуск с Windows', 'Стартует тихо, сразу в трей')}
        ${sw('close_to_tray', 'Закрывать в трей', 'Крестик прячет окно, слежка продолжается')}
        <div class="toggle-row"><div>Полноэкранный режим<small>Также клавиша F11</small></div><button class="btn ghost sm" id="s-full">${ic('i-full')} ${S.full ? 'Выйти' : 'Включить'}</button></div>`
      : `<div class="sec">Фон</div>
        <p class="confirm-text" style="margin:0">Наблюдение идёт в фоне, пока в шторке висит уведомление «Online Eye». Если Android всё равно его закрывает — снимите для приложения ограничения батареи в настройках телефона.</p>`}
      <div class="sec">Аккаунт</div>
      ${guest ? `<div class="me-card"><div class="ava" style="--h:200">${ic('i-user')}</div>
          <div class="t-meta"><div class="t-name">Гостевой режим</div><div class="t-sub">Статус «в сети» недоступен</div></div>
          <button class="btn primary sm" id="s-login">Войти</button></div>`
      : `<div class="me-card">${avaHtml({ id: me.id || 1, name: me.name || '?' })}
          <div class="t-meta"><div class="t-name">${esc(me.name || 'Аккаунт')}</div><div class="t-sub">${me.username ? '@' + esc(me.username) : esc(me.phone || '')}</div></div>
          <button class="icon-btn" id="s-logout" title="Выйти">${ic('i-logout')}</button></div>`}
      ${guest ? '' : `<div class="sec">Данные</div>
        <div class="row-btns" style="margin-top:0">
          <button class="btn ghost" id="s-archive">${ic('i-archive')} Журналы и графики</button>
          ${desk ? `<button class="btn ghost" id="s-folder">${ic('i-folder')} Открыть папку</button>` : ''}
        </div>`}
      <div class="about">Online Eye ${esc(S.version)} · данные хранятся только на этом устройстве</div>
    </div>`);
  const save = (key, value) => invoke('set_setting', { key, value }).then(() => { S.settings[key] = value; }).catch(e => toast(errText(e), 'err'));

  $$('.theme-opt', m.el).forEach(b => (b.onclick = () => {
    $$('.theme-opt', m.el).forEach(x => x.classList.toggle('sel', x === b));
    setTheme(b.dataset.t);
    save('theme', b.dataset.t);
    if (S.tab === 'history') setTimeout(() => drawCharts(false), 50);
  }));
  $$('.switch', m.el).forEach(b => (b.onclick = async () => {
    const k = b.dataset.k, v = !S.settings[k];
    b.classList.toggle('on', v);
    try { await invoke('set_setting', { key: k, value: v }); S.settings[k] = v; }
    catch (e) { b.classList.toggle('on', !v); toast(errText(e), 'err'); }
  }));
  $$('.seg[data-k]', m.el).forEach(g => (g.onclick = e => {
    const b = e.target.closest('button');
    if (!b) return;
    $$('button', g).forEach(x => x.classList.toggle('sel', x === b));
    save(g.dataset.k, Number(b.dataset.v));
  }));
  const drawSounds = () => {
    const box = $('#s-sounds', m.el);
    if (!box) return;
    const cur = S.settings.sound || 'drop';
    box.innerHTML = SOUNDS.filter(([k]) => k !== 'custom' || S.customSound).map(([k, n]) => `<div class="sound-row ${cur === k ? 'sel' : ''}" data-s="${k}">
      <span class="radio"></span><span class="nm">${n}</span>
      ${k === 'none' ? '' : `<button class="icon-btn" data-play="${k}" title="Прослушать">${ic('i-play')}</button>`}</div>`).join('');
  };
  drawSounds();
  const sounds = $('#s-sounds', m.el);
  if (sounds) sounds.onclick = e => {
    const play = e.target.closest('[data-play]');
    if (play) { playSound(play.dataset.play, S.settings.volume ?? 100); return; }
    const row = e.target.closest('.sound-row');
    if (!row) return;
    save('sound', row.dataset.s).then(() => { drawSounds(); playSound(row.dataset.s, S.settings.volume ?? 100); });
  };
  const gvol = $('#s-vol', m.el);
  if (gvol) {
    gvol.oninput = () => { $('#s-vol-v', m.el).textContent = gvol.value + '%'; };
    gvol.onchange = () => save('volume', Number(gvol.value)).then(() => playSound(S.settings.sound || 'drop', Number(gvol.value)));
  }
  const up = $('#s-upload', m.el), file = $('#s-file', m.el);
  if (up) up.onclick = () => file.click();
  if (file) file.onchange = () => { const f = file.files[0]; file.value = ''; if (f) openTrimmer(f, drawSounds); };
  const test = $('#s-test', m.el);
  if (test) test.onclick = () => invoke('test_notification', { target: null }).catch(e => toast(errText(e), 'err'));
  const dcb = $('#s-dc', m.el);
  if (dcb) dcb.onclick = () => { m.close(); openDiscordBot(); };
  const dcg = $('#s-dc-guide', m.el);
  if (dcg) dcg.onclick = () => { m.close(); openDiscordGuide(0); };
  // Fresh bot state for the line above (Settings may open from the Telegram tab).
  if (dcb) invoke('discord_status').then(st => {
    S.discState = st;
    const el = $('#s-dc-st', m.el);
    if (el) el.textContent = st.has_token ? (st.state === 'ok' ? `подключён · ${st.me || 'бот'} · серверов: ${st.guilds || 0}` : DC_STATES[st.state] || '') : 'не подключён — нужен свой бот';
  }).catch(() => {});
  const full = $('#s-full', m.el);
  if (full) full.onclick = async () => { await toggleFull(); full.innerHTML = `${ic('i-full')} ${S.full ? 'Выйти' : 'Включить'}`; };
  const folder = $('#s-folder', m.el);
  if (folder) folder.onclick = () => invoke('open_data_dir').catch(e => toast(errText(e), 'err'));
  const arch = $('#s-archive', m.el);
  if (arch) arch.onclick = () => { m.close(); openArchive(); };
  // ---- this device as a server
  const hostBox = $('#host-box', m.el);
  const drawHost = async () => {
    if (!hostBox) return;
    let h;
    try { h = await invoke('host_info'); } catch (e) { hostBox.innerHTML = `<div class="note-small">${esc(errText(e))}</div>`; return; }
    hostBox.hidden = !h.on;
    if (!h.on) return;
    const ts = h.addrs.find(a => a.kind === 'tailscale');
    const lan = h.addrs.filter(a => a.kind !== 'tailscale');
    const state = h.error ? `<span class="bad">✕ ${esc(h.error)}</span>` : h.running ? '<span class="good">● Сервер работает</span>' : '<span>запуск…</span>';
    hostBox.innerHTML = `
      <div class="host-line">${state}</div>
      <div class="host-line">${ts ? `<span class="good">✓ Tailscale: <b class="mono">${esc(ts.ip)}</b></span>` : `<span class="warn">Tailscale не найден</span> — <a class="link" data-open="https://tailscale.com/download">установите</a> и войдите тем же аккаунтом, что и на другом устройстве. Пока работает только в одной Wi-Fi-сети.`}</div>
      ${lan.length ? `<div class="host-line muted">В домашней сети: ${lan.map(a => `<span class="mono">${esc(a.ip)}</span>`).join(', ')}</div>` : ''}
      <label class="field" style="margin-top:8px"><span>Код подключения для другого устройства</span>
        <input class="input mono" id="host-code" readonly value="${esc(h.code || '')}"></label>
      <div class="row-btns" style="margin-top:0">
        <button class="btn primary" id="host-send">${ic('i-arrow')} Отправить в Избранное</button>
        <button class="btn ghost" id="host-copy">Копировать</button>
        <button class="btn ghost" id="host-new" title="Старый код перестанет работать">Новый код</button>
      </div>
      ${S.platform === 'android' ? '<p class="note-small">Держите телефон на зарядке и не закрывайте уведомление «Online Eye наблюдает».</p>' : '<p class="note-small">Если Windows спросит про брандмауэр — нажмите «Разрешить доступ». Компьютер не должен уходить в сон.</p>'}`;
    $('#host-copy', hostBox).onclick = async () => {
      const inp = $('#host-code', hostBox);
      try { await navigator.clipboard.writeText(inp.value); toast('Код скопирован', 'ok'); }
      catch { inp.select(); document.execCommand('copy'); toast('Код скопирован', 'ok'); }
    };
    const send = $('#host-send', hostBox);
    send.onclick = () => busy(send, async () => {
      try {
        await invoke('send_to_saved', { text: `Online Eye — код подключения:\n${h.code}\n\nВставьте его на другом устройстве: Настройки → Связь устройств → Подключиться.` });
        toast('Код отправлен в «Избранное» Telegram', 'ok');
      } catch (e) { toast(errText(e), 'err'); }
    });
    const nw = $('#host-new', hostBox);
    nw.onclick = async () => {
      if (!(await confirmDlg('Новый код?', 'Устройства со старым кодом перестанут получать журнал, пока вы не введёте на них новый.', 'Создать', false))) return;
      try { await invoke('host_new_token'); drawHost(); } catch (e) { toast(errText(e), 'err'); }
    };
  };
  const hostOn = $('#host-on', m.el);
  if (hostOn) {
    hostOn.onclick = async () => {
      const v = !S.settings.host_on;
      hostOn.classList.toggle('on', v);
      try {
        await invoke('set_setting', { key: 'host_on', value: v });
        S.settings.host_on = v;
        setTimeout(drawHost, 700);
        if (!v) hostBox.hidden = true;
      } catch (e) { hostOn.classList.toggle('on', !v); toast(errText(e), 'err'); }
    };
    if (S.settings.host_on) drawHost();
  }
  // paste a connect code: http://IP:PORT#TOKEN  (or "address token")
  const codeIn = $('#srv-code', m.el);
  if (codeIn) codeIn.oninput = () => {
    const v = codeIn.value.trim();
    const m1 = v.match(/(https?:\/\/[^\s#]+)#([\w-]{8,})/) || v.match(/(\S+:\d+)\s+([\w-]{8,})/);
    if (m1) {
      $('#srv-url', m.el).value = m1[1];
      $('#srv-token', m.el).value = m1[2];
      codeIn.classList.add('ok-flash');
      setTimeout(() => codeIn.classList.remove('ok-flash'), 900);
    }
  };

  // ---- connect to another device / server
  const srvStatus = $('#srv-status', m.el);
  const showSrv = (html, kind = '') => { if (srvStatus) srvStatus.innerHTML = `<span style="color:${kind === 'ok' ? 'var(--accent)' : kind === 'err' ? 'var(--danger)' : 'inherit'}">${html}</span>`; };
  const describe = v => {
    const tg = { ok: 'Telegram подключён', not_logged_in: 'на сервере не выполнен вход в Telegram — запустите <span class="mono">online-eye-server login</span>', offline: 'сервер не может достучаться до Telegram', session_ended: 'сессия на сервере завершена — выполните login заново' }[v.telegram] || v.telegram;
    const who = v.kind === 'app' ? `Online Eye на ${esc(v.device || 'устройстве')}` : `Сервер ${esc(v.version)}`;
    return `${who} · ${tg}${v.me ? ' · аккаунт ' + esc(v.me.name) : ''} · следит за ${v.targets}`;
  };
  const srvCheck = async () => {
    const url = $('#srv-url', m.el).value.trim(), token = $('#srv-token', m.el).value.trim();
    if (!url || !token) { showSrv('Укажите адрес и токен', 'err'); return null; }
    showSrv('Проверяю…');
    try { const v = await invoke('server_check', { url, token }); showSrv(describe(v), v.telegram === 'ok' ? 'ok' : ''); return v; }
    catch (e) { showSrv(esc(errText(e)), 'err'); return null; }
  };
  const ck = $('#srv-check', m.el);
  if (ck) ck.onclick = () => busy(ck, srvCheck);
  const tg = $('#srv-toggle', m.el);
  if (tg) tg.onclick = () => busy(tg, async () => {
    if (S.settings.server_on) {
      await save('server_on', false);
      showSrv('Отключено. Уже скачанные записи остаются в журналах.');
    } else {
      const v = await srvCheck();
      if (!v) return;
      await save('server_url', $('#srv-url', m.el).value.trim());
      await save('server_token', $('#srv-token', m.el).value.trim());
      await save('server_on', true);
      try { await invoke('server_sync'); showSrv(describe(v) + ' · синхронизировано', 'ok'); toast('Устройства связаны — журнал и список людей синхронизируются', 'ok'); }
      catch (e) { showSrv(esc(errText(e)), 'err'); }
    }
    setTimeout(() => {
      if (!tg.isConnected) return;
      tg.className = `btn ${S.settings.server_on ? 'danger' : 'primary'}`;
      tg.textContent = S.settings.server_on ? 'Отключить' : 'Подключить';
    }, 0);
  });
  if (srvStatus && S.settings.server_on) {
    invoke('server_status').then(st => {
      if (st.error) showSrv('Последняя синхронизация не удалась: ' + esc(st.error), 'err');
      else if (st.last_ok) showSrv('Подключено · синхронизировано ' + esc(fmtAgo(st.last_ok)), 'ok');
      else showSrv('Подключено · синхронизация…');
    }).catch(() => {});
  }

  const login = $('#s-login', m.el);
  if (login) login.onclick = () => { m.close(); guestLogin(); };
  const lo = $('#s-logout', m.el);
  if (lo) lo.onclick = async () => {
    if (!(await confirmDlg('Выйти из Telegram?', 'Наблюдение остановится. Журналы сохранятся и вернутся, если войти в этот же аккаунт снова.', 'Выйти'))) return;
    try {
      await invoke('logout');
      m.close();
      S.selected = null; S.view = 'person'; S.archive.clear();
      applyState(await invoke('get_state'));
    } catch (e) { toast(errText(e), 'err'); }
  };
}

boot().catch(e => { console.error(e); toast(errText(e), 'err'); });
