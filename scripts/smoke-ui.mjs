// Pilote la véritable application (WebView2) : chaque page doit s'afficher
// sans erreur. Lecture seule : aucune action de modification n'est déclenchée.
// Usage : node scripts/smoke-ui.mjs <NeoGet.exe> <dossier de sortie>
import { spawn } from 'node:child_process'
import { mkdirSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { chromium } from 'playwright-core'

const [exe, output] = [resolve(process.argv[2]), resolve(process.argv[3])]
const port = 9333
mkdirSync(output, { recursive: true })

const app = spawn(exe, [], {
  stdio: 'ignore',
  env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` }
})

let exited = null
app.on('exit', code => (exited = code))

async function connect() {
  let last = ''
  for (let attempt = 0; attempt < 60; attempt++) {
    try {
      const browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`)
      const page = browser.contexts()[0]?.pages()[0]
      if (page) return page
      last = 'aucune page exposée'
    } catch (error) {
      // L'application démarre encore.
      last = String(error).split('\n')[0]
    }
    if (exited !== null) throw new Error(`L'application s'est arrêtée (code ${exited}).`)
    await new Promise(done => setTimeout(done, 1000))
  }
  throw new Error(`L'application ne répond pas : ${last}`)
}

const problems = []
try {
  const page = await connect()
  page.on('pageerror', error => problems.push(`exception : ${error.message}`))
  page.on('console', message => message.type() === 'error' && problems.push(`console : ${message.text()}`))
  await page.waitForSelector('nav button')

  const sections = await page.locator('aside nav button').count()
  for (let i = 0; i < sections; i++) {
    await page.locator('aside nav button').nth(i).click()
    const tabs = Math.max(1, await page.locator('header nav button').count())
    for (let j = 0; j < tabs; j++) {
      const tab = page.locator('header nav button').nth(j)
      if (tabs > 1) await tab.click()
      await page.waitForSelector('main h1')
      // Windows Update peut chercher longtemps : la page doit seulement tenir.
      await page
        .waitForFunction(() => !document.querySelector('main .animate-spin'), null, { timeout: 90_000 })
        .catch(() => console.log('  (lecture encore en cours)'))
      // Laisse finir les transitions d'apparition.
      await page.waitForTimeout(700)
      const title = await page.locator('main h1').first().innerText()
      const name = `${String(i).padStart(2, '0')}-${j}`
      await page.screenshot({ path: join(output, `${name}.png`) })
      console.log(`OK  ${name} ${title}`)
    }
  }
  // Second passage en français, sur les pages reprises dans la documentation.
  await page.evaluate(() => localStorage.setItem('neoget-lang', 'fr'))
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.reload()
  await page.waitForSelector('nav button')
  for (const label of ['Sécurité', 'Réparation', 'Performances', 'Tableau de bord']) {
    await page.locator('aside nav button', { hasText: label }).click()
    await page.waitForFunction(() => !document.querySelector('main .animate-spin'), null, { timeout: 90_000 }).catch(() => {})
    await page.waitForTimeout(700)
    const name = `fr-${label.normalize('NFD').replace(/[^a-z]/gi, '').toLowerCase()}`
    await page.screenshot({ path: join(output, `${name}.png`) })
    console.log(`OK  ${name}`)
  }
  if (sections !== 10) problems.push(`10 sections attendues, ${sections} trouvées`)
} catch (error) {
  problems.push(String(error))
} finally {
  app.kill()
}

if (problems.length) {
  console.error(problems.join('\n'))
  process.exit(1)
}
console.log('Interface validée.')
process.exit(0)
