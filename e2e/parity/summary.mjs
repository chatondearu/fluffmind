// Prints a Markdown summary of a parity run (Playwright JSON report) for $GITHUB_STEP_SUMMARY.
// Usage: node e2e/parity/summary.mjs playwright-report/results.json
import { existsSync, readFileSync } from 'node:fs'

const file = process.argv[2]
if (!file || !existsSync(file)) {
  console.log('No parity report found.')
  process.exit(0)
}

const rows = []
const walk = (suite) => {
  for (const spec of suite.specs ?? []) {
    for (const t of spec.tests) {
      const diff = t.annotations.find(a => a.type === 'parity-diff')
      rows.push({ title: spec.title, project: t.projectName, status: t.status, diff: diff?.description })
    }
  }
  for (const s of suite.suites ?? []) walk(s)
}
for (const s of JSON.parse(readFileSync(file, 'utf8')).suites) walk(s)

const LABEL = { expected: 'pass', unexpected: 'FAIL', flaky: 'flaky', skipped: 'to do / skipped' }
const out = ['## UI parity', '']
for (const project of [...new Set(rows.map(r => r.project))]) {
  const mine = rows.filter(r => r.project === project)
  const count = s => mine.filter(r => r.status === s).length
  out.push(`**${project}**: ${count('expected')} pass, ${count('unexpected')} fail, ${count('flaky')} flaky, ${count('skipped')} to do / skipped`, '')
  const notable = mine.filter(r => r.status === 'unexpected' || r.status === 'flaky' || r.diff)
  if (notable.length) {
    out.push('| Test | Result |', '| ---- | ------ |')
    for (const r of notable) out.push(`| ${r.title} | ${r.diff ? `screen differs (reported): ${r.diff}` : LABEL[r.status]} |`)
    out.push('')
  }
}
console.log(out.join('\n'))
