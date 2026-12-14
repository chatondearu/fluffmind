// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { createApp, h, nextTick, ref } from 'vue'
import { createI18n } from 'vue-i18n'

import en from '../../i18n/en.json'
import fr from '../../i18n/fr.json'
import SchemaForm from '../components/settings/SchemaForm.vue'
import type { ModuleField, ModuleInfo, ModuleValue } from './modules'
import { inputType, modulesRefusal, vaultModules } from './modules'

const SCHEMA: ModuleField[] = [
  { name: 'url', type: 'url', required: true, label: 'f.url' },
  { name: 'folder', type: 'string', required: false, default: 'notes', label: 'f.folder', help: 'f.folderHelp' },
  { name: 'interval', type: 'int', required: false, default: '5', label: 'f.interval' },
  { name: 'mode', type: 'enum', required: true, default: 'sync', options: ['backup', 'sync'], label: 'f.mode' },
  { name: 'encrypt', type: 'bool', required: false, default: 'true', label: 'f.encrypt' },
  { name: 'password', type: 'secret', required: true, label: 'f.password' },
]
const MESSAGES = {
  ...en,
  f: { url: 'Address', folder: 'Folder', folderHelp: 'Where files go', interval: 'Every', mode: 'Mode', encrypt: 'Encrypt', password: 'Password' },
}

const unmounts: (() => void)[] = []
afterEach(() => unmounts.splice(0).forEach(u => u()))

function mount(secrets: Record<string, boolean>, initial: Record<string, ModuleValue> = {}) {
  const el = document.createElement('div')
  document.body.append(el)
  const value = ref<Record<string, ModuleValue>>(initial)
  const app = createApp({
    render: () => h(SchemaForm, {
      'module': 'demo',
      'schema': SCHEMA,
      'modelValue': value.value,
      secrets,
      'onUpdate:modelValue': (next: Record<string, ModuleValue>) => { value.value = next },
    }),
  })
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en: MESSAGES }, missingWarn: false, fallbackWarn: false }))
  app.mount(el)
  unmounts.push(() => {
    app.unmount()
    el.remove()
  })
  return { el, value }
}

const input = (el: HTMLElement, label: string) => {
  const found = [...el.querySelectorAll('label')].find(l => l.textContent?.trim().startsWith(label))
  const id = found?.getAttribute('for')
  return (id ? el.querySelector(`#${CSS.escape(id)}`) : null) as HTMLInputElement | HTMLSelectElement | null
}

describe('SchemaForm', () => {
  it('renders each field type with its control, defaults and labels', () => {
    const { el } = mount({})
    expect(input(el, 'Address (required)')?.getAttribute('type')).toBe('url')
    expect((input(el, 'Folder') as HTMLInputElement).value).toBe('notes')
    expect(el.textContent).toContain('Where files go')
    expect(input(el, 'Every')?.getAttribute('type')).toBe('number')
    const select = input(el, 'Mode (required)') as HTMLSelectElement
    expect(select.tagName).toBe('SELECT')
    expect([...select.options].map(o => o.value)).toEqual(['backup', 'sync'])
    expect(select.value).toBe('sync')
    // Ids carry the module's id, so two forms on one page never share one.
    expect(select.id).toBe('module-demo-mode')
    expect(el.querySelector('[role="checkbox"], input[type="checkbox"]')).not.toBeNull()
    // A secret not set yet: an empty password field.
    const secret = input(el, 'Password (required)') as HTMLInputElement
    expect(secret.getAttribute('type')).toBe('password')
    expect(secret.value).toBe('')
    expect(el.textContent).toContain('Not set')
  })

  it('emits edits as a new value object', async () => {
    const { el, value } = mount({})
    const folder = input(el, 'Folder') as HTMLInputElement
    folder.value = 'docs'
    folder.dispatchEvent(new Event('input'))
    await nextTick()
    expect(value.value.folder).toBe('docs')
  })

  it('never shows a stored secret, only (set) and Change', async () => {
    const { el } = mount({ password: true })
    expect(input(el, 'Password (required)')).toBeNull()
    expect(el.querySelector('[data-secret-state]')?.textContent?.trim()).toBe('(set)')
    expect(el.querySelector('input[type="password"]')).toBeNull()
    const change = [...el.querySelectorAll('button')].find(b => b.textContent?.trim() === 'Change')!
    // Its name says which secret it changes.
    expect(change.getAttribute('aria-label')).toBe('Change Password')
    change.click()
    await nextTick()
    // Changing gives an empty write-only field, never the old value.
    const field = el.querySelector<HTMLInputElement>('input[type="password"]')!
    expect(field.value).toBe('')
    expect(el.querySelector('[data-secret-state]')).toBeNull()
    // A set secret being replaced is not "Not set".
    expect(el.textContent).not.toContain('Not set')
  })
})

describe('module helpers', () => {
  it('maps field types to input types', () => {
    expect(SCHEMA.map(inputType)).toEqual(['url', 'text', 'number', 'text', 'text', 'password'])
  })

  it('lists for a vault the vault modules the instance allows', () => {
    const base = { network: true, schema: [], i18nPrefix: 'x' }
    const modules: ModuleInfo[] = [
      { ...base, id: 'a', scope: 'vault', instance: true, vaults: { notes: false } },
      { ...base, id: 'b', scope: 'vault', instance: false, vaults: { notes: false } },
      { ...base, id: 'c', scope: 'instance', instance: true, vaults: {} },
      { ...base, id: 'd', scope: 'vault', instance: true, vaults: { work: true } },
    ]
    expect(vaultModules(modules, 'notes').map(m => m.id)).toEqual(['a'])
  })

  it('reads why module switches are read-only from /api/admin/vaults', () => {
    // An open instance refuses every config edit with 403.
    expect(modulesRefusal(null, { statusCode: 403 })).toBe('openInstance')
    // A `--vault` server has no fluffmind.toml to edit.
    expect(modulesRefusal({ editable: false })).toBe('notEditable')
    expect(modulesRefusal({ editable: true })).toBeNull()
    // Any other failure leaves the switches on: the server still answers each one.
    expect(modulesRefusal(null, { statusCode: 500 })).toBeNull()
    expect(modulesRefusal(null, new Error('offline'))).toBeNull()
  })

  it('has every module string in English and French', () => {
    const keys = (o: object, prefix = ''): string[] => Object.entries(o).flatMap(([k, v]) =>
      typeof v === 'object' ? keys(v, `${prefix}${k}.`) : [`${prefix}${k}`])
    const pick = (messages: Record<string, unknown>) => [
      ...keys(messages.modules as object, 'modules.'),
      ...keys((messages.settings as Record<string, object>).modules!, 'settings.modules.'),
    ].sort()
    expect(pick(en).length).toBeGreaterThan(0)
    expect(pick(fr)).toEqual(pick(en))
  })
})
