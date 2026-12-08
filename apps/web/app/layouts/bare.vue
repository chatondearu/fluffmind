<template>
  <!-- Pages without the shell (onboarding, UI-8): no sidebar, no top bar. The lock and
       sign-in pages are the binary's own (lock.html): nothing of the SPA runs before them. -->
  <main id="main">
    <slot />
  </main>
</template>
