// Trusted workflow_run publisher. Only fixed fields from a small raw JSON artifact cross the boundary.
const suites = ['Rust', 'Python', 'Frontend', 'Acceptance']
const seconds = value => Number.isFinite(value) && value >= 0 && value < 1e7
const count = value => Number.isSafeInteger(value) && value >= 0
const marker = '<!-- ourpanel-test-results -->'
const maxReportBytes = 16 * 1024
const unavailable = '**Test summary unavailable. Check the workflow logs.**'

function renderArtifact(data) {
  // Octokit decodes JSON responses but returns bytes for binary content types.
  if (data instanceof ArrayBuffer || data instanceof Uint8Array) {
    if (data.byteLength > maxReportBytes) return unavailable
    data = Buffer.from(data).toString('utf8')
  }
  const text = typeof data === 'string' ? data : JSON.stringify(data)
  if (Buffer.byteLength(text) > maxReportBytes) return unavailable
  return render(typeof data === 'string' ? JSON.parse(data) : data)
}

function render(report) {
  if (!report || !Array.isArray(report.slow) || typeof report.incomplete !== 'boolean') {
    throw new Error('Missing test report')
  }
  const lines = ['Suite | Passed | Failed | Skipped | Test time (sum)', '---|---:|---:|---:|---:']
  const totals = [0, 0, 0, 0]
  for (const suite of suites) {
    const row = report.suites?.[suite]
    if (!row && report.incomplete) continue
    if (!Array.isArray(row) || row.length !== 4 || !row.slice(0, 3).every(count) || !seconds(row[3])) {
      throw new Error('Invalid suite totals')
    }
    row.forEach((value, index) => { totals[index] += value })
    lines.push(`${suite} | ${row[0]} | ${row[1]} | ${row[2]} | ${row[3].toFixed(3)}s`)
  }
  lines.push(`**Total** | ${totals[0]} | ${totals[1]} | ${totals[2]} | ${totals[3].toFixed(3)}s`)
  if (report.incomplete) lines.push('', '**Incomplete reports. Check the workflow logs.**')
  const slow = report.slow.concat(report.scenarios ?? []).sort((a, b) => b[2] - a[2])
  if (slow.length) lines.push('', 'Slowest tests:')
  for (const [suite, name, duration] of slow.slice(0, 5)) {
    if (!suites.includes(suite) || typeof name !== 'string' || !seconds(duration)) {
      throw new Error('Invalid test entry')
    }
    const safe = name.slice(0, 180).replace(/[^a-zA-Z0-9 .:/+_()-]/g, ' ')
    lines.push(`- ${duration.toFixed(3)}s · ${suite} · \`${safe}\``)
  }
  return lines.join('\n')
}

async function publish(github, context) {
  const run = context.payload.workflow_run
  const repo = context.repo
  const head = run.head_repository
  if (!head || !run.head_branch) return
  const { data: pulls } = await github.rest.pulls.list({
    ...repo, state: 'open', head: `${head.owner.login}:${run.head_branch}`,
  })
  const matches = pulls.filter(pr => pr.head.repo?.id === head.id && pr.head.ref === run.head_branch &&
    pr.head.sha === run.head_sha && pr.base.repo.id === context.payload.repository.id)
  if (matches.length !== 1) return
  const issue_number = matches[0].number
  const { data } = await github.rest.actions.listWorkflowRunArtifacts({
    ...repo, run_id: run.id, name: 'review.json',
  })
  const artifact = data.artifacts[0]
  let summary = unavailable
  if (data.total_count === 1 && artifact.name === 'review.json' && !artifact.expired && artifact.size_in_bytes <= maxReportBytes) {
    // The REST endpoint calls the format zip even for archive:false. Never extract an archive.
    const response = await github.rest.actions.downloadArtifact({ ...repo, artifact_id: artifact.id, archive_format: 'zip' })
    summary = renderArtifact(response.data)
  }
  const comments = await github.paginate(github.rest.issues.listComments, { ...repo, issue_number, per_page: 100 })
  const previous = comments.find(comment => comment.user.login === 'github-actions[bot]' && comment.body.startsWith(marker))
  const priorRun = previous?.body.match(/\/actions\/runs\/(\d+)/)
  if (priorRun && Number(priorRun[1]) > run.id) return
  const current = await github.rest.pulls.get({ ...repo, pull_number: issue_number })
  if (current.data.state !== 'open' || current.data.head.sha !== run.head_sha) return
  const url = `${context.serverUrl}/${repo.owner}/${repo.repo}/actions/runs/${run.id}`
  const body = `${marker}\n### Tests · ${run.head_sha.slice(0, 7)}\n\n${summary}\n\n[Individual results, coverage and artifacts](${url})`
  if (previous) await github.rest.issues.updateComment({ ...repo, comment_id: previous.id, body })
  else await github.rest.issues.createComment({ ...repo, issue_number, body })
}

module.exports = { publish, render, renderArtifact }
