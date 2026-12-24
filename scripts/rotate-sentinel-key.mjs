// Rotation de la clé HMAC d'intégrité du module SDD d'Agent Commons.
//
// La clé vit hors Git : le chemin opérationnel attendu par « agent-commons sdd » est
// <projet>/.agent-commons/sdd/integrity.key (ignoré par Git) et une copie de
// sauvegarde est placée dans un dossier applicatif protégé par ACL.
//
// La clé n'est jamais affichée : seul un identifiant (SHA-256 tronqué) est
// publié, comme un identifiant de clé AWS.
//
// Usage : node scripts/rotate-sentinel-key.mjs [--project <chemin>] [--store <chemin>]

import { createHash, createHmac, randomBytes } from 'node:crypto'
import { spawnSync } from 'node:child_process'
import { mkdirSync, readFileSync, readdirSync, writeFileSync, existsSync, chmodSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'

const args = process.argv.slice(2)
function argValue(name, fallback) {
  const index = args.indexOf(name)
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback
}

const projectRoot = resolve(argValue('--project', process.cwd()))
const sentinelDir = join(projectRoot, '.agent-commons', 'sdd')
const operationalKeyPath = join(sentinelDir, 'integrity.key')
const storeDir = resolve(
  argValue('--store', join(process.env.LOCALAPPDATA || join(homedir(), 'AppData', 'Local'), 'SentinelSDD'))
)
const storedKeyPath = join(storeDir, 'integrity.key')

// Canonicalisation identique à celle d'Agent Commons (src/sdd/evidence.ts).
function stable(value) {
  if (Array.isArray(value)) return `[${value.map(stable).join(',')}]`
  if (value && typeof value === 'object') {
    return `{${Object.entries(value)
      .filter(([, item]) => item !== undefined)
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([key, item]) => `${JSON.stringify(key)}:${stable(item)}`)
      .join(',')}}`
  }
  return JSON.stringify(value)
}

function withoutIntegrity(record) {
  const { integrity: _integrity, integrityState: _integrityState, ...value } = record
  return value
}

function evidenceTag(record, key) {
  return createHmac('sha256', key).update(stable(withoutIntegrity(record))).digest('hex')
}

// Restreint l'accès au fichier courant et à SYSTEM uniquement.
function harden(filePath) {
  if (process.platform !== 'win32') {
    try {
      chmodSync(filePath, 0o600)
    } catch {
      /* best effort */
    }
    return
  }
  const user = process.env.USERNAME
  const result = spawnSync(
    'icacls',
    [filePath, '/inheritance:r', '/grant:r', `${user}:(F)`, 'SYSTEM:(F)'],
    { windowsHide: true, encoding: 'utf8' }
  )
  if (result.status !== 0) {
    console.error(`[rotation] Avertissement : durcissement ACL incomplet sur ${filePath}`)
  }
}

function writeSecret(path, hexKey) {
  mkdirSync(dirname(path), { recursive: true })
  writeFileSync(path, `${hexKey}\n`, { encoding: 'utf8', mode: 0o600 })
  harden(path)
}

function dirname(path) {
  const index = path.lastIndexOf('\\')
  const slash = path.lastIndexOf('/')
  const cut = Math.max(index, slash)
  return cut <= 0 ? path.slice(0, 2) : path.slice(0, cut)
}

// 1. Génération de la nouvelle clé (CSPRNG, 256 bits).
const key = randomBytes(32)
const hexKey = key.toString('hex')
const keyId = createHash('sha256').update(key).digest('hex').slice(0, 16)

// 2. Remplacement de la clé opérationnelle (l'ancienne devient inutilisable).
const previous = existsSync(operationalKeyPath);
writeSecret(operationalKeyPath, hexKey)

// 3. Copie protégée hors du dépôt.
writeSecret(storedKeyPath, hexKey)

// 4. Régénération des preuves d'intégrité avec la nouvelle clé.
const validationsDir = join(sentinelDir, 'validations')
let resigned = 0
if (existsSync(validationsDir)) {
  for (const name of readdirSync(validationsDir)) {
    if (!name.endsWith('.json')) continue
    const filePath = join(validationsDir, name)
    let record
    try {
      record = JSON.parse(readFileSync(filePath, 'utf8'))
    } catch {
      continue
    }
    if (record.version !== 2 || !record.integrity) continue
    const tag = evidenceTag(record, key)
    if (record.integrity.tag === tag) continue
    record.integrity = { algorithm: 'hmac-sha256', tag }
    writeFileSync(filePath, `${JSON.stringify(record, null, 2)}\n`, 'utf8')
    resigned += 1
  }
}

console.log(`[rotation] Nouvelle clé générée (CSPRNG, 256 bits), identifiant ${keyId}`)
console.log(`[rotation] Clé opérationnelle : ${operationalKeyPath} (hors Git, ACL utilisateur + SYSTEM)`)
console.log(`[rotation] Copie de sauvegarde : ${storedKeyPath}`)
console.log(`[rotation] Ancienne clé remplacée : ${previous ? 'oui' : 'aucune clé précédente présente'}`)
console.log(`[rotation] Preuves d'intégrité régénérées : ${resigned}`)
console.log('[rotation] Aucune clé n\'a été affichée.')
