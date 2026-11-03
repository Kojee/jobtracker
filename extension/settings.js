// Shared by popup.js and options.js: where the Job Tracker app listens and the bearer token it requires.
const DEFAULT_SERVER = 'http://127.0.0.1:47831'

async function loadSettings() {
  const { server, token } = await chrome.storage.sync.get(['server', 'token'])
  return { server: (server || DEFAULT_SERVER).trim().replace(/\/+$/, ''), token: (token || '').trim() }
}
