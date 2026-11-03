// Injected into application forms by popup.js (chrome.scripting.executeScript serialises this function, so it
// must not reference anything outside its own body). Fills only empty fields and outlines what it touched:
// green = filled by the tracker, amber = a question it could not answer.
function fillForm(data) {
  const STOP = new Set(['the', 'and', 'you', 'your', 'are', 'for', 'with', 'what', 'have', 'this', 'that', 'our',
    'please', 'any', 'how', 'why', 'did', 'does', 'will', 'would', 'can', 'from', 'about', 'which', 'who', 'its'])
  const norm = (s) => (s || '').toLowerCase().replace(/[*:?✱]/g, ' ').replace(/\s+/g, ' ').trim()
  const words = (s) => new Set(norm(s).split(/[^a-z0-9]+/).filter(w => w.length > 2 && !STOP.has(w)))
  const INPUTS = 'input:not([type=hidden]):not([type=submit]):not([type=button]):not([type=checkbox]):not([type=search]), textarea, select'

  function labelOf(el) {
    const parts = []
    for (const l of el.labels || []) parts.push(l.innerText)
    if (el.getAttribute('aria-label')) parts.push(el.getAttribute('aria-label'))
    for (const id of (el.getAttribute('aria-labelledby') || '').split(/\s+/).filter(Boolean)) {
      const t = document.getElementById(id); if (t) parts.push(t.innerText)
    }
    if (!parts.length) {
      // Lever / Ashby / custom forms: the question text sits in a sibling element of the field's container.
      let anc = el.parentElement
      for (let i = 0; anc && i < 5; i++, anc = anc.parentElement) {
        if (otherFields(anc, el).length) break
        const lab = anc.querySelector('label, legend, .application-label, [class*="label"], [class*="question"]')
        if (lab && lab.innerText.trim()) { parts.push(lab.innerText); break }
      }
    }
    if (!parts.length && el.placeholder) parts.push(el.placeholder)
    return norm([...new Set(parts.map(norm))].join(' '))
  }

  function otherFields(container, el) {
    return [...container.querySelectorAll(INPUTS)].filter(f => f !== el && !(el.type === 'radio' && f.type === 'radio' && f.name === el.name))
  }

  // The question of a radio group: the fieldset legend, or the text of the largest container holding only this
  // group, minus the option labels.
  function radioQuestion(group) {
    const legend = group[0].closest('fieldset')?.querySelector('legend')?.innerText
    if (legend) return norm(legend)
    let box = null
    for (let anc = group[0].parentElement, i = 0; anc && i < 6; i++, anc = anc.parentElement) {
      if (otherFields(anc, group[0]).length) break
      box = anc
    }
    let text = box ? box.innerText : ''
    for (const r of group) for (const l of r.labels || []) text = text.replace(l.innerText, ' ')
    return norm(text)
  }

  function setValue(el, value) {
    const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype
      : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype
    Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, value)  // React-controlled inputs ignore el.value =
    for (const type of ['input', 'change', 'blur']) el.dispatchEvent(new Event(type, { bubbles: true }))
  }
  const mark = (el, ok) => { el.style.outline = `2px solid ${ok ? '#16a34a' : '#d97706'}`; el.style.outlineOffset = '1px' }
  const visible = (el) => el.type === 'file' || !!(el.offsetParent || el.getClientRects().length)

  const f = data.fields || {}
  const RULES = [
    ['first_name', /first.?name|given.?name|\bfname\b|firstname/],
    ['last_name', /last.?name|surname|family.?name|\blname\b|lastname/],
    ['email', /e-?mail/],
    ['phone', /phone|mobile|telephone/],
    ['linkedin', /linkedin/],
    ['github', /github/],
    ['website', /website|portfolio|personal.?(site|url|page)|urls\[other\]/],
    ['current_company', /current.?(company|employer)|^org$|organi[sz]ation/],
    ['current_title', /current.?(job.?)?(title|role|position)/],
    ['city', /\bcity\b|^location\b|where are you (based|located)|current location/],
    ['country', /^country\b|country of residence/],
    ['full_name', /full.?name|^name$|^your name$|systemfield_name|legal name/],
  ]
  function standardKey(el, label) {
    const keys = norm([el.name, el.id, el.getAttribute('autocomplete')].join(' '))
    if (el.type === 'email') return 'email'
    if (el.type === 'tel') return 'phone'
    const shortLabel = label.length <= 60 ? label : ''  // a long question mentioning "organisation" is not the company field
    for (const [key, re] of RULES) if (re.test(shortLabel) || re.test(norm(el.name)) || re.test(norm(el.id))) return key
    if (/given-name/.test(keys)) return 'first_name'
    if (/family-name/.test(keys)) return 'last_name'
    return null
  }

  const answers = (data.answers || []).map(a => ({ ...a, words: words(a.question), q: norm(a.question) }))
  function bestAnswer(label) {
    if (label.length < 3) return null
    const lw = words(label)
    let best = null, bestScore = 0
    for (const a of answers) {
      let score = 0
      if (a.q.length >= 10 && (label.includes(a.q) || a.q.includes(label))) score = 1
      else if (lw.size && a.words.size) {
        let common = 0; for (const w of lw) if (a.words.has(w)) common++
        score = (2 * common) / (lw.size + a.words.size)
      }
      if (score > bestScore) { best = a; bestScore = score }  // position answers come first and win ties
    }
    return bestScore >= 0.5 ? best : null
  }
  // A select / radio answer like "Yes, I have the right to work in the EU" picks the option it starts with.
  const optionFor = (options, answer) => {
    const a = norm(answer)
    return options.find(o => norm(o.text) && (a === norm(o.text) || a.startsWith(norm(o.text) + ' ') || a.startsWith(norm(o.text) + ',')))
  }

  const result = { filled: [], files: [], unmatched: [], suggestions: [] }
  const fields = [...document.querySelectorAll(INPUTS)].filter(el => !el.disabled && !el.readOnly && visible(el))

  // Files first: some ATSs parse the uploaded CV and overwrite the text fields with what they found. One file per
  // kind: the input labelled for it (not an "autofill from resume" helper), else the first unlabelled one for the CV.
  const fileInputs = fields.filter(el => el.type === 'file' && !(el.files && el.files.length))
    .map(el => ({ el, label: labelOf(el) + ' ' + norm(el.name + ' ' + el.id) }))
  const targets = {
    cover_letter: fileInputs.find(x => /cover/.test(x.label)),
    cv: fileInputs.find(x => /resume|\bcv\b|curriculum/.test(x.label) && !/autofill|auto-fill|parse/.test(x.label))
      || fileInputs.find(x => !/cover|autofill/.test(x.label)),
  }
  for (const [kind, target] of Object.entries(targets)) {
    const file = target && data.files && data.files[kind]
    if (!file) continue
    const el = target.el
    const bytes = Uint8Array.from(atob(file.b64), c => c.charCodeAt(0))
    const dt = new DataTransfer()
    dt.items.add(new File([bytes], file.name, { type: 'application/pdf' }))
    el.files = dt.files
    for (const type of ['input', 'change']) el.dispatchEvent(new Event(type, { bubbles: true }))
    result.files.push(kind)
    const box = el.closest('div') || el
    mark(box, true)
  }

  const radioGroups = new Set()
  for (const el of fields) {
    if (el.type === 'file') continue
    if (el.type === 'radio') {
      if (radioGroups.has(el.name)) continue
      radioGroups.add(el.name)
      const group = fields.filter(r => r.type === 'radio' && r.name === el.name)
      if (group.some(r => r.checked)) continue
      const label = radioQuestion(group)
      const ans = bestAnswer(label)
      const pick = ans && optionFor(group.map(r => ({ el: r, text: (r.labels?.[0]?.innerText || r.value) })), ans.answer)
      if (pick) { pick.el.click(); mark(pick.el, true); result.filled.push(label) }
      else result.unmatched.push(label)
      continue
    }
    const label = labelOf(el)
    // React-select style dropdowns (Greenhouse, Ashby) ignore typed values: suggest the answer instead.
    if (el.getAttribute('role') === 'combobox' || el.getAttribute('aria-autocomplete') === 'list') {
      const key = standardKey(el, label)
      const suggestion = (key && f[key]) || bestAnswer(label)?.answer
      if (suggestion && !el.value) { mark(el, false); result.suggestions.push(`${label} → ${suggestion}`) }
      continue
    }
    if (el instanceof HTMLSelectElement) {
      if (el.selectedIndex > 0 && el.value) continue
      const ans = bestAnswer(label)
      const pick = ans && optionFor([...el.options].map(o => ({ el: o, text: o.text })), ans.answer)
      if (pick) { setValue(el, pick.el.value); mark(el, true); result.filled.push(label) }
      else if (el.required) { mark(el, false); result.unmatched.push(label) }
      continue
    }
    if (el.value) continue
    const key = el instanceof HTMLTextAreaElement ? null : standardKey(el, label)
    let value = key ? f[key] : null
    if (!value && el instanceof HTMLTextAreaElement && data.coverLetterText &&
        (/cover.?letter/.test(label + ' ' + norm(el.name + ' ' + el.id)) || el.name === 'comments')) value = data.coverLetterText
    if (!value && !key) value = bestAnswer(label)?.answer
    if (value) { setValue(el, value); mark(el, true); result.filled.push(`${label || key} = ${value.slice(0, 40)}`) }
    else if (el.required || el instanceof HTMLTextAreaElement) { mark(el, false); result.unmatched.push(label || el.name) }
  }
  result.unmatched = [...new Set(result.unmatched.filter(Boolean))]
  return result
}
