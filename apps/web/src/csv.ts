export function exportCSV(filename: string, data: (string | number)[][]) {
  function cell(value: number | string) {
    const text = String(value).replace(/[\r\n\t]+/g, ' ')
    const safe = /^\s*[=+@-]/.test(text) ? "'" + text : text
    return '"' + safe.replaceAll('"', '""') + '"'
  }
  const csv = data.map(row => row.map(cell).join(';')).join('\r\n')
  const url = URL.createObjectURL(new Blob(['\uFEFF', csv], { type: 'text/csv;charset=utf-8' }))
  const link = document.createElement('a')
  link.href = url
  link.download = filename
  link.click()
  window.setTimeout(() => URL.revokeObjectURL(url), 1000)
}
