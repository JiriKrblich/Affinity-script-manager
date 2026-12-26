const menu = document.querySelector('.menu')
const navigation = document.querySelector('#navigation')
menu.hidden = false
menu.addEventListener('click', () => {
  menu.setAttribute('aria-expanded', String(menu.getAttribute('aria-expanded') !== 'true'))
})
navigation.addEventListener('click', () => menu.setAttribute('aria-expanded', 'false'))
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && menu.getAttribute('aria-expanded') === 'true') {
    menu.setAttribute('aria-expanded', 'false')
    menu.focus()
  }
})

// Suggest a platform, but let the visitor pick the processor explicitly.
const platform = navigator.userAgentData?.platform || navigator.platform
const os = /win/i.test(platform) ? 'windows' : /linux/i.test(platform) ? 'linux' : 'mac'
document.querySelector(`input[name=os][value=${os}]`).checked = true

const preview = document.querySelector('dialog')
const image = preview.querySelector('img')
for (const link of document.querySelectorAll('.preview')) {
  link.addEventListener('click', event => {
    if (!preview.showModal || event.metaKey || event.ctrlKey || event.shiftKey) return
    event.preventDefault()
    image.src = link.href
    image.alt = link.querySelector('img').alt
    preview.showModal()
  })
}
preview.addEventListener('click', event => {
  if (event.target === preview) preview.close()
})
