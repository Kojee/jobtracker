# Job Tracker (Chrome extension)

Install: `chrome://extensions` → enable Developer mode → "Load unpacked" → select this folder. After updating,
press the reload icon on the extension's card. The Job Tracker app must be running.

## Connect it to the app

Open the extension's options (right-click the icon → Options, or the "Server and token settings" link in the popup):

- **Server URL**: the app's local server, `http://127.0.0.1:47831` by default. Change it only if you changed the
  port in the app.
- **Token**: copy it from the app's **Connect your agent** screen. Every request the extension makes carries it as
  `Authorization: Bearer <token>`. Until it is set, the popup shows a hint.

**Test connection** checks that the app answers and accepts the token. Settings live in `chrome.storage.sync`.
The extension may talk to any port on `127.0.0.1` and `localhost`.

## Fill an application form

Open a posting from the Apply queue (or any application form) and click the extension icon:

- The popup finds the tracked position from the page URL (posting page, its `/apply` form, or a company page
  embedding Greenhouse with `?gh_jid=`). If it can't, pick a prepared position from the list.
- **Autofill this form** fills empty fields only: contact details (Profile → Application details), the tailored CV
  and cover letter PDFs, the cover letter text where a form asks for it, and answers whose question matches the
  field label (the position's /prep answers first, then Profile → Saved answers). Plain selects and radio
  buttons are picked when the answer starts with the option ("No, I'm an EU citizen" → "No").
  Green outline = filled, amber = still yours to answer; dropdown widgets (Greenhouse/Ashby) are listed with the
  suggested answer since they don't accept typed values.
- Review everything, submit, then **Mark as applied** (freezes the CV and letter as sent).

## Capture a page for /scan

**Capture this page for /scan** POSTs the rendered DOM to `/api/captures/`; the next `/scan` turns it into
positions (captures are never dropped by the location/keyword filters). Use it for careers pages that only render
in a real browser.

## Endpoints used

`GET /api/autofill/?url=|position=`, `GET /api/documents/<id>/pdf/`, `POST /api/captures/`,
`GET /api/positions/ready/` (position picker), `PATCH /api/positions/<id>/` (mark as applied), and `GET /health`
(options page test).
