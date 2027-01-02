// Renaming a sign-in identifier is deliberate, unlike editing a display name.
export function nameEditor(label: string, value: string, limit: number, save: (name: string) => Promise<void>) {
  const form = document.createElement('form')
  form.className = 'name-editor'
  form.method = 'post'
  const caption = document.createElement('label')
  caption.textContent = label
  const field = document.createElement('input')
  field.autocomplete = 'off'
  field.autocapitalize = 'none'
  field.spellcheck = false
  field.maxLength = limit
  field.required = true
  caption.append(field)
  const revert = document.createElement('button')
  revert.type = 'button'
  revert.textContent = '↶'
  revert.title = `Revert ${label.toLowerCase()} changes`
  revert.setAttribute('aria-label', revert.title)
  const action = document.createElement('button')
  action.className = 'primary'
  form.append(caption, revert, action)

  function edit(active: boolean) {
    field.readOnly = revert.hidden = !active
    field.value = value
    action.textContent = active ? 'Save' : 'Edit'
    action.setAttribute('aria-label', `${action.textContent} ${label.toLowerCase()}`)
    if (active) field.focus()
  }
  edit(false)
  revert.onclick = () => { edit(false); action.focus() }
  form.onsubmit = async event => {
    event.preventDefault()
    if (field.readOnly) return edit(true)
    if (field.value === value) return edit(false)
    field.readOnly = true
    try { await save(field.value) }
    finally { field.readOnly = false } // Successful saves replace this card.
  }
  return form
}
