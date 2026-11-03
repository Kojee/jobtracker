const $ = (id) => document.getElementById(id)
const say = (text, cls = '') => { $('msg').textContent = text; $('msg').className = 'msg ' + cls }

async function init() {
  const { server, token } = await loadSettings()
  $('server').value = server
  $('token').value = token
}

async function save() {
  const server = ($('server').value.trim() || DEFAULT_SERVER).replace(/\/+$/, '')
  const token = $('token').value.trim()
  await chrome.storage.sync.set({ server, token })
  $('server').value = server
  return { server, token }
}

$('save').addEventListener('click', async () => {
  await save()
  say('Saved.', 'ok')
})

$('test').addEventListener('click', async () => {
  const { server, token } = await save()
  say('Testing…')
  try {
    // /health needs no token; the autofill lookup does, so it checks both reachability and the token.
    const health = await fetch(server + '/health')
    if (!health.ok) throw new Error(`server answered ${health.status}`)
    const r = await fetch(server + '/api/autofill/?' + new URLSearchParams({ url: 'https://example.com/' }), {
      headers: token ? { Authorization: `Bearer ${token}` } : {},
    })
    if (r.status === 401 || r.status === 403) throw new Error('the server rejected the token')
    if (!r.ok) throw new Error(`${r.status} ${await r.text()}`)
    say('Connected.', 'ok')
  } catch (e) {
    say('Failed: ' + e.message + (e instanceof TypeError ? ' (is the Job Tracker app running?)' : ''), 'err')
  }
})

init()
