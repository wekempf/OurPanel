const dependabotId = 49699333 // GitHub.com's dependabot[bot], not a matching branch or display name.

function eligible(pr, repositoryId) {
  return pr.state === 'open' && pr.user?.id === dependabotId && pr.user.type === 'Bot' &&
    pr.base.ref === 'main' && pr.base.repo.id === repositoryId && pr.head.repo?.id === repositoryId &&
    pr.head.ref.startsWith('dependabot/')
}

async function requestRebases(github, commenter, context) {
  const { repo, sha } = context
  const repositoryId = context.payload.repository.id
  const { pulls, issues, repos } = github.rest
  const currentMain = async () => (await repos.getBranch({ ...repo, branch: 'main' })).data.commit.sha
  if (await currentMain() !== sha) return

  const open = await github.paginate(pulls.list, { ...repo, state: 'open', base: 'main', per_page: 100 })
  let authorId
  for (const pr of open) {
    if (!eligible(pr, repositoryId)) continue
    const head = pr.head.sha
    const { data: comparison } = await repos.compareCommitsWithBasehead({
      ...repo, basehead: `${sha}...${head}`, per_page: 1,
    })
    if (!(comparison.behind_by > 0)) continue
    if (!commenter) throw new Error('Set the DEPENDABOT_REBASE_TOKEN Actions secret to request rebases.')
    authorId ??= (await commenter.rest.users.getAuthenticated()).data.id

    const issue = { ...repo, issue_number: pr.number }
    const body = `@dependabot rebase\n\n<!-- ourpanel-rebase:${sha}:${head} -->`
    const comments = await github.paginate(issues.listComments, { ...issue, per_page: 100 })
    if (comments.some(comment => comment.user?.id === authorId && comment.body === body)) continue

    const { data: latest } = await pulls.get({ ...repo, pull_number: pr.number })
    if (!eligible(latest, repositoryId) || latest.head.sha !== head) continue
    if (await currentMain() !== sha) return
    await commenter.rest.issues.createComment({ ...issue, body })
    console.log(`Requested a Dependabot rebase on PR #${pr.number}.`)
  }
}

module.exports = { eligible, requestRebases }
