const { test } = require('node:test')
const assert = require('node:assert/strict')
const { randomUUID, randomInt } = require('node:crypto')
const { publish, render, renderArtifact } = require('../test-comment.cjs')

test('decoded JSON, text and binary downloads produce the same validated table', () => {
  const report = { incomplete: true, suites: { Acceptance: [5, 0, 0, 2.5] }, slow: [] }
  const text = JSON.stringify(report)
  const bytes = new TextEncoder().encode(text)

  const summaries = [report, text, bytes.buffer, Buffer.from(bytes)].map(renderArtifact)

  assert.deepEqual(summaries, Array(4).fill(render(report)))
})

test('the acceptance row includes counts and summed duration', () => {
  const report = { incomplete: true, suites: { Acceptance: [5, 0, 0, 2.5] }, slow: [] }

  const summary = render(report)

  assert.match(summary, /Acceptance \| 5 \| 0 \| 0 \| 2\.500s/)
})

test('incomplete reports are labelled', () => {
  const report = { incomplete: true, suites: {}, slow: [] }

  const summary = render(report)

  assert.match(summary, /Incomplete reports/)
})

test('the download limit applies to UTF-8 bytes even after JSON decoding', () => {
  const report = { incomplete: true, slow: [], extra: 'é'.repeat(8192) }

  const summary = renderArtifact(report)

  assert.match(summary, /Test summary unavailable/)
})

test('test names cannot inject links, mentions or new lines into a comment', () => {
  const report = { incomplete: true, suites: {}, slow: [['Rust', '`\n@team [click](https://example.org)', 1]] }

  const markdown = render(report)

  assert.doesNotMatch(markdown, /@team|\[click\]|`\n@/)
})

test('invalid counts cannot supply arbitrary comment text', () => {
  const report = { incomplete: true, suites: { Rust: ['@team', 0, 0, 0] }, slow: [] }

  assert.throws(() => render(report), /Invalid suite totals/)
})

test('a run for a previous head never fetches an artifact or posts a comment', async () => {
  const repo = { id: randomInt(1, 100000), owner: { login: randomUUID() } }
  const ref = randomUUID()
  const run = { head_repository: repo, head_branch: ref, head_sha: 'old' }
  const pulls = { list: async () => ({ data: [{ head: { repo, ref, sha: 'new' } }] }) }

  const result = await publish({ rest: { pulls } }, { payload: { workflow_run: run } })

  assert.equal(result, undefined)
})

test('the total includes acceptance scenarios', () => {
  const report = { incomplete: false, suites: { Rust: [80, 0, 0, 4], Python: [26, 0, 0, 8], Frontend: [4, 0, 0, 0.1], Acceptance: [5, 0, 0, 2] }, slow: [] }

  const summary = render(report)

  assert.match(summary, /Total\*\* \| 115/)
})

test('the timing list includes named acceptance scenarios', () => {
  const report = { incomplete: true, suites: { Acceptance: [1, 0, 0, 1] }, slow: [], scenarios: [['Acceptance', 'Open Whiteboard', 1]] }

  const summary = render(report)

  assert.match(summary, /1\.000s · Acceptance · `Open Whiteboard`/)
})

test('repeat runs update only the bot comment for the matching open PR', async () => {
  const repo = { id: randomInt(1, 100000), owner: { login: randomUUID() } }
  const ref = randomUUID()
  const sha = randomUUID()
  const run = { id: 11, head_repository: repo, head_branch: ref, head_sha: sha }
  const pr = { number: 3, state: 'open', head: { repo, ref, sha }, base: { repo } }
  const results = { incomplete: true, suites: {}, slow: [] }
  const bytes = Buffer.from(JSON.stringify(results))
  const artifact = { id: 5, name: 'review.json', size_in_bytes: bytes.length }
  const comments = [{ id: 7, user: { login: 'contributor' }, body: '<!-- ourpanel-test-results -->' }]
  const issues = {
    createComment: async ({ body }) => comments.push({ id: 8, user: { login: 'github-actions[bot]' }, body }),
    updateComment: async ({ comment_id, body }) => { comments.find(c => c.id === comment_id).body = body },
  }
  const pulls = { list: async () => ({ data: [pr] }), get: async () => ({ data: pr }) }
  const actions = {
    listWorkflowRunArtifacts: async () => ({ data: { total_count: 1, artifacts: [artifact] } }),
    downloadArtifact: async () => ({ data: results }),
  }
  const github = { rest: { issues, pulls, actions }, paginate: async () => comments }
  const context = { repo, payload: { repository: repo, workflow_run: run } }

  await publish(github, context)
  run.id = 12
  await publish(github, context)
  run.id = 10
  await publish(github, context)

  const published = comments.map(({ id, body }) => ({
    id, content: body.match(/actions\/runs\/\d+/)?.[0] ?? body,
  }))

  assert.deepEqual(published, [
    { id: 7, content: '<!-- ourpanel-test-results -->' },
    { id: 8, content: 'actions/runs/12' },
  ])
})
