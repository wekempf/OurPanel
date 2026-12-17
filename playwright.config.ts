import { defineConfig } from '@playwright/test'
import { cucumberReporter, defineBddConfig } from 'playwright-bdd'

const testDir = defineBddConfig({
  features: 'acceptance/features/**/*.feature',
  steps: 'acceptance/steps/**/*.ts',
  outputDir: 'target/acceptance/generated',
})

export default defineConfig({
  testDir,
  outputDir: 'target/acceptance/diagnostics',
  forbidOnly: true,
  retries: 0,
  webServer: {
    command: 'cargo run --quiet --locked --offline --example fixture',
    wait: { stdout: /OurPanel fixture: http:\/\/127\.0\.0\.1:(?<fixture_port>\d+)\s/ },
    gracefulShutdown: { signal: 'SIGTERM', timeout: 5000 },
  },
  use: {
    browserName: 'chromium',
    timezoneId: 'UTC',
    locale: 'en-US',
    hasTouch: true,
    reducedMotion: 'reduce',
    screenshot: 'only-on-failure',
    trace: 'retain-on-failure',
  },
  reporter: [
    ['list'],
    ['junit', { outputFile: 'target/acceptance/acceptance.xml' }],
    cucumberReporter('html', { outputFile: 'target/acceptance/features.html', skipAttachments: true }),
  ],
})
