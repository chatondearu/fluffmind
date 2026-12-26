// The hero scene plays once when it comes into view (under 5 s), again on Replay.
// Without this script, or with reduced motion, the CSS shows the finished note.
document.addEventListener('DOMContentLoaded', () => {
  const scene = document.querySelector('[data-scene]')
  const play = () => {
    scene.classList.remove('play')
    void scene.offsetWidth // restarts the CSS animations
    scene.classList.add('play')
  }
  new IntersectionObserver((entries, observer) => {
    if (!entries.some(e => e.isIntersecting)) return
    observer.disconnect()
    play()
  }, { threshold: 0.3 }).observe(scene)
  document.querySelector('[data-replay]').addEventListener('click', play)
})
