const $ = (id) => document.getElementById(id)
let tab = null
let info = null  // /api/autofill/ response for the current page or the picked position
let settings = { server: DEFAULT_SERVER, token: '' }  // from the options page (settings.js)

const say = (text, cls = '') => { $('msg').textContent = text; $('msg').className = 'msg ' + cls }
const openOptions = () => chrome.runtime.openOptionsPage()

// Every request to the app carries the bearer token from the options page.
function authFetch(path, opts = {}) {
  const headers = { ...(opts.headers || {}) }
  if (settings.token) headers.Authorization = `Bearer ${settings.token}`
  return fetch(settings.server + path, { ...opts, headers })
}

async function api(path, opts) {
  const r = await authFetch(path, opts)
  if (r.status === 401) throw new Error('401: the app rejected the token (check the extension options)')
  if (!r.ok) throw new Error(`${r.status} ${await r.text()}`)
  return r.json()
}

function showMatch() {
  const p = info.position
  if (p) {
    $('match').innerHTML = ''
    const b = document.createElement('b'); b.textContent = p.company
    $('match').append(b, ` — ${p.title}`, document.createElement('br'))
    const meta = document.createElement('span'); meta.className = 'muted'
    meta.textContent = [p.status, p.tailored_cv ? 'tailored CV' : 'base CV', info.documents.cover_letter ? 'cover letter' : 'no cover letter'].join(' · ')
    $('match').append(meta)
  } else {
    $('match').textContent = 'This page doesn\'t match a tracked position. Pick one below, or fill only your contact details and saved answers (base CV).'
  }
  $('applied').disabled = !p
}

async function loadReady() {
  const ready = await api('/api/positions/ready/')
  const sel = $('pick')
  sel.innerHTML = ''
  sel.append(new Option('— no position (contact details + saved answers) —', ''))
  for (const p of ready) sel.append(new Option(`${p.company_name} — ${p.title}`, p.id))
  sel.style.display = ''
}

async function init() {
  settings = await loadSettings()
  $('hint').style.display = settings.token ? 'none' : 'block'
  ;[tab] = await chrome.tabs.query({ active: true, currentWindow: true })
  try {
    info = await api('/api/autofill/?' + new URLSearchParams({ url: tab.url }))
    showMatch()
    if (!info.position) {
      try { await loadReady() } catch { /* the picker is optional; the page lookup already worked */ }
    }
  } catch (e) {
    const unreachable = e instanceof TypeError  // fetch itself failed: nothing listening at that URL
    $('match').textContent = 'Can\'t reach the tracker: ' + e.message + (unreachable ? ' (is the Job Tracker app running?)' : '')
    $('fill').disabled = $('applied').disabled = true
  }
}

$('options').addEventListener('click', openOptions)
$('hintOptions').addEventListener('click', openOptions)
chrome.storage.onChanged.addListener((changes, area) => {
  if (area === 'sync' && (changes.server || changes.token)) init()
})
$('pick').addEventListener('change', async (e) => {
  try {
    info = await api('/api/autofill/?' + new URLSearchParams(e.target.value ? { position: e.target.value } : {}))
    showMatch()
  } catch (err) { say('Failed: ' + err.message, 'err') }
})

async function pdf(doc) {
  if (!doc) return null
  const r = await authFetch(doc.pdf_url)
  if (!r.ok) throw new Error(`${doc.filename}: ${r.status}`)
  const buf = new Uint8Array(await r.arrayBuffer())
  let bin = ''
  for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode(...buf.subarray(i, i + 0x8000))
  return { name: doc.filename, b64: btoa(bin) }
}

$('fill').addEventListener('click', async () => {
  $('fill').disabled = true
  say('Filling…')
  try {
    const payload = {
      fields: info.fields, answers: info.answers,
      coverLetterText: info.documents.cover_letter?.text || '',
      files: { cv: await pdf(info.documents.cv), cover_letter: await pdf(info.documents.cover_letter) },
    }
    let results
    try {  // forms embedded from an ATS (e.g. Greenhouse on a company site) live in an iframe
      results = await chrome.scripting.executeScript({ target: { tabId: tab.id, allFrames: true }, func: fillForm, args: [payload] })
    } catch {
      results = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: fillForm, args: [payload] })
    }
    const r = { filled: [], files: [], unmatched: [], suggestions: [] }
    for (const { result } of results) if (result) for (const k in r) r[k].push(...result[k])
    let text = `Filled ${r.filled.length} fields` + (r.files.length ? `, attached ${r.files.join(' + ').replace('_', ' ')}` : '') + '.'
    if (r.suggestions.length) text += `\nPick in the dropdowns (amber):\n• ` + r.suggestions.slice(0, 8).map(s => s.slice(0, 120)).join('\n• ')
    if (r.unmatched.length) text += `\nStill to answer (amber):\n• ` + r.unmatched.slice(0, 8).map(s => s.slice(0, 80)).join('\n• ')
    text += '\nCheck everything before submitting.'
    say(text, r.filled.length || r.files.length ? 'ok' : 'err')
  } catch (e) {
    say('Failed: ' + e.message, 'err')
  } finally { $('fill').disabled = false }
})

let confirmApplied = false
$('applied').addEventListener('click', async () => {
  if (!confirmApplied) {
    confirmApplied = true
    $('applied').textContent = 'Click again to confirm (freezes the CV and letter as sent)'
    return
  }
  try {
    await api(`/api/positions/${info.position.id}/`, { method: 'PATCH', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ status: 'applied' }) })
    say(`Marked ${info.position.company} as applied.`, 'ok')
    $('applied').textContent = 'Applied ✓'; $('applied').disabled = true
  } catch (e) { say('Failed: ' + e.message, 'err') }
})

function grab() {
  return { url: location.href, title: document.title, html: document.documentElement.outerHTML, text: document.body ? document.body.innerText : '' }
}

$('capture').addEventListener('click', async () => {
  const btn = $('capture')
  btn.disabled = true; say('Capturing…')
  try {
    const [{ result }] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: grab })
    const data = await api('/api/captures/', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(result) })
    say(`Queued capture #${data.id}. Run /scan to process it.`, 'ok')
  } catch (e) {
    say('Failed: ' + e.message + (e instanceof TypeError ? ' (is the Job Tracker app running?)' : ''), 'err')
  } finally { btn.disabled = false }
})

init()
