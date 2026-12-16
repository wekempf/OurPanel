import 'htmx.org'
import './shell.ts'

// Askama supplies the HTML, so Vite doesn't inject its CSS hot-reload client.
if (import.meta.env.DEV) import('/@vite/client')
