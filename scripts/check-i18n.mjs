// Vérifie que chaque texte affiché possède sa traduction anglaise.
// `--list` affiche les textes manquants au format JSON.
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('..', import.meta.url))
const read = path => readFileSync(join(root, path), 'utf8')
const walk = dir =>
  readdirSync(join(root, dir), { withFileTypes: true }).flatMap(entry =>
    entry.isDirectory() ? walk(`${dir}/${entry.name}`) : [`${dir}/${entry.name}`]
  )
const unquote = text => text.replace(/\\(.)/g, (_, c) => (c === 'n' ? '\n' : c))

export function usedTexts() {
  const texts = new Set()
  const add = text => text && texts.add(text)

  for (const file of walk('src').filter(path => /\.tsx?$/.test(path))) {
    const source = read(file)
    for (const [, quote, text] of source.matchAll(/\bt\(\s*(['"])((?:\\.|(?!\1).)*)\1/g)) if (quote) add(unquote(text))
    // Textes déclarés hors composant puis traduits au rendu.
    if (/navigation\.ts|InventoryView|RepairView|NetworkToolsView|DashboardView|WindowsToolkitView|ui\/index/.test(file)) {
      for (const [, , text] of source.matchAll(/(?:title|label|description|empty): (['"])((?:\\.|(?!\1).)*)\1/g)) add(unquote(text))
      for (const block of source.matchAll(/^const (?:groups|outcomes|shortcuts|titles)\b[\s\S]*?^[\]}]/gm))
        for (const [, , text] of block[0].matchAll(/(['"])((?:\\.|(?!\1).)*)\1/g)) if (/^[A-ZÀ-Þ]/.test(text)) add(unquote(text))
    }
  }

  const labels = JSON.parse(read('src/i18n/labels.json'))
  Object.values(labels.fields).forEach(add)
  Object.values(labels.values).forEach(add)

  for (const rule of JSON.parse(read('src-tauri/resources/cleanup-rules.json')).rules) {
    add(rule.name)
    add(rule.description)
    add(rule.category)
  }
  for (const category of JSON.parse(read('software.json')).categories) {
    add(category.name)
    category.software.forEach(app => add(app.description))
  }
  const tweaks = read('src-tauri/src/tweaks.rs').split('#[cfg(test)]')[0]
  for (const [, , text] of tweaks.matchAll(/(name|description|category|restart_required): (?:Some\()?"((?:\\.|[^"\\])*)"/g))
    if (/[ À-ÿ]|^[A-Z][a-z]+$/.test(text)) add(unquote(text))
  for (const file of ['findings', 'repair', 'report/render']) {
    const source = read(`src-tauri/src/${file}.rs`).split('#[cfg(test)]')[0].replace(/r#"[\s\S]*?"#/g, '')
    for (const [, text] of source.matchAll(/"((?:\\.|[^"\\\n])*)"/g))
      if (/^[A-ZÀ-Þ{].* /.test(text) && !/[$|<]|\{[:}]|\{pad| ; |^No component/.test(text)) add(unquote(text))
    if (file === 'report/render') for (const [, text] of source.matchAll(/(?:tr\(\s*lang,|t\(|=>)\s*"((?:\\.|[^"\\\n])*)"/g)) if (!/^(critical|warning|unknown|na|ok)$/.test(text)) add(unquote(text))
  }
  return texts
}

const catalog = JSON.parse(read('src/i18n/en.json'))
const missing = [...usedTexts()].filter(text => !(text in catalog))

if (process.argv.includes('--list')) {
  console.log(JSON.stringify(missing, null, 1))
} else if (import.meta.url === `file://${process.argv[1]?.replaceAll('\\', '/')}`) {
  console.log(missing.length ? `Traductions absentes :\n${missing.join('\n')}` : 'Traductions complètes.')
  process.exitCode = missing.length ? 1 : 0
}
