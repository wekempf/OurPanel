const { test } = require('node:test')
const assert = require('node:assert/strict')
const { randomUUID, randomInt } = require('node:crypto')
const { eligible, requestRebases } = require('../dependabot-rebase.cjs')

test('only open, same-repository Dependabot updates targeting main qualify', () => {
  const repo = { id: randomInt(1, 100000) }
  const update = {
    state: 'open', user: { id: 49699333, type: 'Bot' },
    base: { repo, ref: 'main' }, head: { repo, ref: `dependabot/${randomUUID()}` },
  }

  const candidates = {
    update,
    human: { ...update, user: { type: 'User', id: 123 } },
    otherBot: { ...update, user: { type: 'Bot', id: 456 } },
    fork: { ...update, head: { ...update.head, repo: { id: repo.id + 1 } } },
    deleted: { ...update, head: { ...update.head, repo: null } },
    closed: { ...update, state: 'closed' },
    feature: { ...update, head: { repo, ref: 'feature/update' } },
    stacked: { ...update, base: { repo, ref: 'feature/parent' } },
  }
  const matches = Object.keys(candidates).filter(key => eligible(candidates[key], repo.id))

  assert.deepEqual(matches, ['update'])
})

test('a delayed run for an older main revision skips PR discovery', async t => {
  const context = { sha: 'old', payload: { repository: { id: randomInt(1, 100000) } } }
  const repos = { getBranch: async () => ({ data: { commit: { sha: 'new' } } }) }

  const paginate = t.mock.fn(async () => [])

  await requestRebases({ rest: { repos, pulls: {} }, paginate }, null, context)

  assert.equal(paginate.mock.callCount(), 0)
})

test('only behind heads get a request, once per pair of main and PR revisions', async () => {
  const repository = { id: randomInt(1, 100000) }
  const repo = { owner: randomUUID(), repo: randomUUID() }
  const context = { repo, sha: 'trunk', payload: { repository } }
  const update = {
    state: 'open', user: { id: 49699333, type: 'Bot' }, number: 21,
    base: { repo: repository, ref: 'main' },
    head: { repo: repository, ref: `dependabot/${randomUUID()}`, sha: 'behind' },
  }
  const current = { ...update, number: 22, head: { ...update.head, sha: 'current' } }
  const pulls = { list: Symbol(), get: async () => ({ data: update }) }
  const repos = {
    getBranch: async () => ({ data: { commit: { sha: 'trunk' } } }),
    compareCommitsWithBasehead: async ({ basehead }) => ({ data: { behind_by: basehead === 'trunk...behind' ? 1 : 0 } }),
  }
  const comments = [{ user: { id: 7 }, body: '@dependabot rebase\n\n<!-- ourpanel-rebase:older:behind -->' }]
  const github = {
    rest: { repos, pulls, issues: { listComments: Symbol() } },
    paginate: async endpoint => endpoint === pulls.list ? [current, update] : comments,
  }
  const posted = []
  const commenter = { rest: {
    users: { getAuthenticated: async () => ({ data: { id: 7 } }) },
    issues: { createComment: async request => {
      posted.push(request)
      comments.push({ user: { id: 7 }, body: request.body })
    } },
  } }

  await requestRebases(github, commenter, context)
  await requestRebases(github, commenter, context)

  assert.deepEqual(posted, [{ ...repo, issue_number: 21, body: '@dependabot rebase\n\n<!-- ourpanel-rebase:trunk:behind -->' }])
})

test('a PR updated during the comparison is left alone', async t => {
  const repository = { id: randomInt(1, 100000) }
  const context = { sha: 'trunk', payload: { repository } }
  const pr = {
    state: 'open', user: { id: 49699333, type: 'Bot' }, number: randomInt(1, 1000),
    base: { repo: repository, ref: 'main' },
    head: { repo: repository, ref: `dependabot/${randomUUID()}`, sha: 'old' },
  }
  const pulls = { list: Symbol(), get: async () => ({ data: { ...pr, head: { ...pr.head, sha: 'updated' } } }) }
  const repos = {
    getBranch: async () => ({ data: { commit: { sha: 'trunk' } } }),
    compareCommitsWithBasehead: async () => ({ data: { behind_by: 1 } }),
  }
  const github = {
    rest: { repos, pulls, issues: { listComments: Symbol() } },
    paginate: async endpoint => endpoint === pulls.list ? [pr] : [],
  }
  const createComment = t.mock.fn()
  const commenter = { rest: {
    users: { getAuthenticated: async () => ({ data: { id: randomInt(1, 1000) } }) },
    issues: { createComment },
  } }

  await requestRebases(github, commenter, context)

  assert.equal(createComment.mock.callCount(), 0)
})
