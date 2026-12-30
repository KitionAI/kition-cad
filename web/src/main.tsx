import { createRoot } from 'react-dom/client'
import { connectHost, createKitStrings, loadPhrases, withPhrases } from '@kition/base/editor'
import '@kition/base/editor/styles.css'
import './app.css'
import { App } from './App'
import { CATALOGS, PHRASES } from './strings'
import manifest from '../../kit.json'
import './commandIcons'

const root = createRoot(document.getElementById('root')!)

// Opened outside a host, the page says where it belongs instead of waiting forever.
const alone = window.setTimeout(() => {
  const t = createKitStrings(CATALOGS, navigator.language)
  root.render(<div className="kui-alone">{t('noHost')}</div>)
}, 3000)

// Kition CAD's translations of its English labels and command titles: the interface catalogs in
// ./i18n/upstream/, and this editor's own.
const UPSTREAM = import.meta.glob('./i18n/upstream/*.tsv', { query: '?raw', import: 'default' })

// The manifest's `exports` are the export dialog's formats, written by `file.export` (KitCommon CM-F4).
void connectHost({ id: 'kit.cad', version: '0.2.2026123007', capabilities: ['ai', 'kdm-state', 'lease', 'presence', 'history-authors'], brand: manifest.ui.brand, display: manifest.ui.display as 'menus' | 'classic', exports: manifest.exports, exportData: manifest.agent.export.data, agent: manifest.agent }).then(async (host) => {
  window.clearTimeout(alone)
  const phrase = withPhrases(await loadPhrases(UPSTREAM, host.init.locale), PHRASES, host.init.locale)
  // No StrictMode: its doubled effects would open the document twice, in two engine workers.
  root.render(<App host={host} phrase={phrase} />)
})
