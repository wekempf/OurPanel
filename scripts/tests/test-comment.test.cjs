const { test } = require('node:test')
const assert = require('node:assert/strict')
const { randomUUID, randomInt } = require('node:crypto')
const { publish, render } = require('../test-comment.cjs')

test('test names cannot inject links, mentions or new lines into a comment', () => {
  const report = { incomplete: true, suites: {}, slow: [['Rust', '`\n@team [click](https://example.org)', 1]] }

  const markdown = render(report)

  assert.match(markdown, /Incomplete reports/)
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

test('repeat runs update only the bot comment for the matching open PR', async () => {
  const repo = { id: randomInt(1, 100000), owner: { login: randomUUID() } }
  const ref = randomUUID()
  const sha = randomUUID()
  const run = { id: 11, head_repository: repo, head_branch: ref, head_sha: sha }
  const pr = { number: 3, state: 'open', head: { repo, ref, sha }, base: { repo } }
  const results = {
    incomplete: false,
    suites: { Rust: [80, 0, 0, 4], Python: [26, 0, 0, 8], Frontend: [4, 0, 0, 0.1], Acceptance: [5, 0, 0, 2] },
    slow: [], scenarios: [['Acceptance', 'Open Whiteboard', 1]],
  }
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
    downloadArtifact: async () => ({ data: bytes }),
  }
  const github = { rest: { issues, pulls, actions }, paginate: async () => comments }
  const context = { repo, payload: { repository: repo, workflow_run: run } }

  await publish(github, context)
  run.id = 12
  await publish(github, context)
  run.id = 10
  await publish(github, context)

  assert.equal(comments.length, 2)
  assert.equal(comments[0].body, '<!-- ourpanel-test-results -->')
  assert.match(comments[1].body, /Total\*\* \| 115/)
  assert.match(comments[1].body, /1\.000s · Acceptance · `Open Whiteboard`/)
  assert.match(comments[1].body, /actions\/runs\/12/)
})
