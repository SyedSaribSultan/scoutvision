// Runs inside the rendered page and returns what is wrong with it, as a list of texts.
(() => {
  const problems = [...window.__errors.map((error) => `page error: ${error}`)]
  if (!document.querySelector('.app')) return ['the page is empty', ...problems]
  const name = (element) => {
    const text = (element.innerText || element.getAttribute('aria-label') || '').trim().replace(/\s+/g, ' ').slice(0, 40)
    return `<${element.tagName.toLowerCase()}${element.className && typeof element.className === 'string' ? `.${element.className.split(' ').join('.')}` : ''}>${text && ` "${text}"`}`
  }
  const scrolls = (style) => /auto|scroll/.test(style.overflow)
  const parents = (element) => {
    const list = []
    for (let parent = element.parentElement; parent; parent = parent.parentElement) list.push([parent, getComputedStyle(parent)])
    return list
  }

  const root = document.documentElement
  if (root.scrollWidth > innerWidth || document.body.scrollWidth > innerWidth) problems.push(`horizontal overflow: the page is ${Math.max(root.scrollWidth, document.body.scrollWidth)} wide`)

  for (const element of document.querySelectorAll('.app *')) {
    const style = getComputedStyle(element)
    const box = element.getBoundingClientRect()
    if (!element.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true }) || !box.width || !box.height || element.closest('svg svg, svg > *')) continue
    const around = parents(element)

    if (scrolls(style) && element.scrollWidth > element.clientWidth + 1) problems.push(`horizontal overflow: ${name(element)} is ${element.scrollWidth} in ${element.clientWidth}`)

    // Something inside a scrolling part may reach out of the window. The part itself may not.
    if (!around.some(([, parent]) => scrolls(parent))) {
      const out = [['left', -box.left], ['top', -box.top], ['right', box.right - innerWidth], ['bottom', box.bottom - innerHeight]].filter(([, by]) => by > 0.5)
      if (out.length) problems.push(`outside the window: ${name(element)} ${out.map(([side, by]) => `${side} by ${Math.ceil(by)}`).join(', ')}`)
    }

    // Text cut off by its own box or by one around it. An ellipsis is fine where the page says so.
    const text = [...element.childNodes].filter((node) => node.nodeType === 3 && node.data.trim())
    if (!text.length || element.closest('[data-may-shorten]')) continue
    const range = document.createRange()
    range.setStartBefore(text[0])
    range.setEndAfter(text.at(-1))
    const words = range.getBoundingClientRect()
    for (const [parent, its] of [[element, style], ...around]) {
      if (scrolls(its)) break
      if (its.overflow === 'visible') continue
      const frame = parent.getBoundingClientRect()
      if (words.left < frame.left - 1 || words.right > frame.right + 1 || words.top < frame.top - 1 || words.bottom > frame.bottom + 1) {
        problems.push(`clipped text: ${name(element)} in ${name(parent)}`)
        break
      }
    }
  }
  return problems
})()
