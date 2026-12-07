export interface SelectOption {
  value: string
  label: string
  /** Language of the label when it differs from the page (a language named in itself). */
  lang?: string
}

/** One segment of a SegmentedControl or one tab of Tabs. */
export interface SegmentOption {
  value: string
  label: string
  /** UnoCSS icon class shown before the label, e.g. `i-lucide-code`. */
  icon?: string
}
