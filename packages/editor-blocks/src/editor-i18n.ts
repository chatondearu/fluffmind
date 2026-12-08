import { inject, provide, type InjectionKey } from 'vue'

/**
 * The editor's strings come from the host app's message files (PRD-044 decision 1): the app
 * provides a translator for keys such as `slash.text` (the web app maps them to `editor.*`).
 * Without one, the key itself shows, so a missing translation is visible, not silent.
 */
export type EditorTranslate = (key: string, params?: Record<string, unknown>) => string

const editorTranslateKey: InjectionKey<EditorTranslate> = Symbol('editorTranslate')

const keyOnly: EditorTranslate = key => key

export function provideEditorTranslate(t: EditorTranslate): void {
  provide(editorTranslateKey, t)
}

export function useEditorT(): EditorTranslate {
  return inject(editorTranslateKey, keyOnly)
}
